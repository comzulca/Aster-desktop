//! Create-only publication for the host-generated Office archives.
use super::{parse_relative_path, windows_fs, Root, WorkspaceError};
use crate::office_package::MAX_ARCHIVE;
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    mem::{offset_of, size_of, size_of_val},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    ptr,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, GENERIC_READ, GENERIC_WRITE, HANDLE},
    Storage::FileSystem::{
        FileDispositionInfo, FileDispositionInfoEx, SetFileInformationByHandle, DELETE,
        FILE_DISPOSITION_FLAG_ON_CLOSE, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
        FILE_FLAG_DELETE_ON_CLOSE, FILE_FLAG_OPEN_REPARSE_POINT, FILE_INFO_BY_HANDLE_CLASS,
        FILE_RENAME_INFO,
    },
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExportError {
    Denied,
    Exists,
    Failed,
    Expired,
}

use ExportError::{Denied, Exists, Expired, Failed};

#[repr(C)]
struct IoStatusBlock {
    status_or_pointer: usize,
    information: usize,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetInformationFile(
        file: HANDLE,
        status: *mut IoStatusBlock,
        information: *const std::ffi::c_void,
        length: u32,
        information_class: i32,
    ) -> i32;
    fn RtlNtStatusToDosError(status: i32) -> u32;
}

pub(crate) struct Destination {
    root: Root,
    names: Vec<String>,
    path: PathBuf,
}

fn absent(path: &Path) -> Result<(), ExportError> {
    match windows_fs::require_absent(path) {
        Ok(()) => Ok(()),
        Err(WorkspaceError::Conflict) => Err(Exists),
        Err(_) => Err(Denied),
    }
}

impl Destination {
    /// Only the native chooser supplies this path. The directory and its
    /// ancestors remain anchored until the operation and review end.
    pub(crate) fn selected(path: &Path, extension: &str) -> Result<Self, ExportError> {
        if !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            return Err(Denied);
        }
        let root =
            windows_fs::select_root(path.parent().ok_or(Denied)?.to_owned()).map_err(|_| Denied)?;
        let names = windows_fs::selected_relative_path(&root, path).map_err(|_| Denied)?;
        if names.len() != 1 {
            return Err(Denied);
        }
        let directory = windows_fs::pin_creation_parent(&root, &names).map_err(|_| Denied)?;
        absent(&directory.target_path)?;
        Ok(Self {
            root,
            names,
            path: directory.target_path,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn publish(&self, bytes: &[u8], deadline: Instant) -> Result<(), ExportError> {
        if Instant::now() >= deadline {
            return Err(Expired);
        }
        if bytes.is_empty() || bytes.len() > MAX_ARCHIVE {
            return Err(Failed);
        }
        let parent =
            windows_fs::pin_creation_parent(&self.root, &self.names).map_err(|_| Denied)?;
        absent(&parent.target_path)?;
        let nonce = windows_fs::random_nonce().map_err(|_| Failed)?;
        let stage = self
            .path
            .with_file_name(format!(".aster-office-{nonce}.tmp"));
        let mut staged = Staged::new(&stage).map_err(|_| Failed)?;
        staged.file.write_all(bytes).map_err(|_| Failed)?;
        staged.file.sync_all().map_err(|_| Failed)?;
        staged.file.seek(SeekFrom::Start(0)).map_err(|_| Failed)?;
        let mut check = Vec::new();
        (&mut staged.file)
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut check)
            .map_err(|_| Failed)?;
        if check != bytes {
            return Err(Failed);
        }
        windows_fs::check_root(&self.root).map_err(|_| Denied)?;
        if Instant::now() >= deadline {
            return Err(Expired);
        }
        staged.publish(&self.names[0]).map_err(|error| {
            match error.raw_os_error().map(|n| n as u32) {
                Some(ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) => Exists,
                _ => Failed,
            }
        })
    }
}

struct Staged {
    file: File,
    published: bool,
}

fn file_information<T>(
    file: &File,
    kind: FILE_INFO_BY_HANDLE_CLASS,
    value: &T,
    size: u32,
) -> io::Result<()> {
    // SAFETY: The file is open for this call. Each caller uses the documented
    // buffer type and passes its initialized byte extent for the given class.
    let success = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            kind,
            ptr::from_ref(value).cast(),
            size,
        )
    };
    if success == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

impl Staged {
    fn new(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
            .create_new(true)
            .write(true)
            .share_mode(0)
            // Arm cleanup at creation. The ON_CLOSE information class cannot
            // set this state on a handle opened without DELETE_ON_CLOSE.
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_DELETE_ON_CLOSE)
            .open(path)?;
        Ok(Self {
            file,
            published: false,
        })
    }

    fn disposition(&self, flags: u32) -> io::Result<()> {
        let info = FILE_DISPOSITION_INFO_EX { Flags: flags };
        file_information(
            &self.file,
            FileDispositionInfoEx,
            &info,
            size_of_val(&info) as u32,
        )
    }

    fn publish(&mut self, leaf: &str) -> io::Result<()> {
        let valid = parse_relative_path(leaf).is_ok_and(|parts| parts.as_slice() == [leaf]);
        if !valid {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[repr(C)]
        struct Rename {
            replace_existing: u32,
            root_directory: HANDLE,
            name_bytes: u32,
            name: [u16; 4097],
        }
        const FILE_RENAME_INFORMATION: i32 = 10;
        const _: () = assert!(offset_of!(Rename, name) == offset_of!(FILE_RENAME_INFO, FileName));
        let mut rename = Rename {
            replace_existing: 0,
            root_directory: ptr::null_mut(),
            name_bytes: 0,
            name: [0; 4097],
        };
        let mut length = 0;
        for code in leaf.encode_utf16() {
            if code == 0 || length == rename.name.len() - 1 {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            rename.name[length] = code;
            length += 1;
        }
        rename.name_bytes = (length * size_of::<u16>()) as u32;
        // A bare NT name with a null root stays beside this exact handle.
        // Unlike an absolute Win32 rename, it need not reopen the pinned
        // parents for writing. ReplaceIfExists stays false in the kernel.
        self.disposition(FILE_DISPOSITION_FLAG_ON_CLOSE)?;
        let mut result = IoStatusBlock {
            status_or_pointer: 0,
            information: 0,
        };
        let input_len = size_of::<FILE_RENAME_INFO>() + length * size_of::<u16>();
        // SAFETY: the synchronous, exclusive DELETE handle and zero-filled
        // repr(C) buffer are live, with a bounded UTF-16 byte count.
        let status = unsafe {
            NtSetInformationFile(
                self.file.as_raw_handle(),
                &mut result,
                ptr::from_ref(&rename).cast(),
                input_len as u32,
                FILE_RENAME_INFORMATION,
            )
        };
        if status != 0 {
            // SAFETY: converts an NTSTATUS value without touching the file.
            let code = unsafe { RtlNtStatusToDosError(status) };
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        self.published = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.published {
            // windows-sys 0.101 models this Win32 BOOLEAN as a byte.
            let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
            let _ = file_information(
                &self.file,
                FileDispositionInfo,
                &info,
                size_of_val(&info) as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Duration};

    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new() -> Self {
            let mut failures = Vec::new();
            // Windows TEMP may use a short-name alias (e.g. RUNNER~1).
            // Select a disposable directory through the production gate.
            for (location, base) in [
                ("checkout", std::env::current_dir().ok()),
                (
                    "local app data",
                    std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
                ),
                ("temp", Some(std::env::temp_dir())),
            ] {
                let Some(base) = base else { continue };
                let path = base.join(format!(
                    "aster-office-test-{}",
                    windows_fs::random_nonce().unwrap()
                ));
                if let Err(error) = fs::create_dir(&path) {
                    failures.push(format!("{location}: create {:?}", error.kind()));
                    continue;
                }
                match Destination::selected(&path.join("fixture.xlsx"), "xlsx") {
                    Ok(_) => return Self(path),
                    Err(error) => {
                        failures.push(format!("{location}: {error:?}"));
                        fs::remove_dir(&path).unwrap();
                    }
                }
            }
            panic!("No eligible local NTFS Office fixture directory: {failures:?}");
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn office_publishes_a_new_file_and_cleans_the_staging_name() {
        let directory = Sandbox::new();
        let selected = directory.0.join("Test export é.xlsx");
        let target = Destination::selected(&selected, "xlsx").unwrap();
        target
            .publish(
                b"synthetic Office archive fixture",
                Instant::now() + Duration::from_secs(10),
            )
            .unwrap();
        assert_eq!(
            fs::read(&selected).unwrap(),
            b"synthetic Office archive fixture"
        );
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    }

    #[test]
    fn office_rejects_a_destination_created_after_review_and_never_replaces_it() {
        let directory = Sandbox::new();
        let selected = directory.0.join("Test export.xlsx");
        let target = Destination::selected(&selected, "xlsx").unwrap();
        fs::write(&selected, "already present").unwrap();
        assert_eq!(
            target.publish(b"new content", Instant::now() + Duration::from_secs(10)),
            Err(Exists)
        );
        assert_eq!(fs::read_to_string(&selected).unwrap(), "already present");
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    }

    #[test]
    fn office_expired_review_denies_any_write_and_wrong_extension_is_denied() {
        let directory = Sandbox::new();
        assert!(matches!(
            Destination::selected(&directory.0.join("wrong.xlsm"), "xlsx"),
            Err(Denied)
        ));
        let document = directory.0.join("Document.docx");
        assert!(matches!(
            Destination::selected(&document, "xlsx"),
            Err(Denied)
        ));
        assert!(Destination::selected(&document, "docx").is_ok());
        let target = Destination::selected(&directory.0.join("Expired.xlsx"), "xlsx").unwrap();
        assert_eq!(target.publish(b"fixture", Instant::now()), Err(Expired));
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
    }

    #[test]
    fn office_handle_rename_refuses_late_conflict_and_discards_the_stage() {
        let directory = Sandbox::new();
        let stage_path = directory.0.join("stage.tmp");
        let target = directory.0.join("Existing.xlsx");
        let mut staged = Staged::new(&stage_path).unwrap();
        staged.file.write_all(b"candidate").unwrap();
        fs::write(&target, b"existing").unwrap();
        assert!(matches!(
            staged
                .publish("Existing.xlsx")
                .unwrap_err()
                .raw_os_error()
                .map(|code| code as u32),
            Some(ERROR_ALREADY_EXISTS | ERROR_FILE_EXISTS)
        ));
        drop(staged);
        assert_eq!(fs::read(&target).unwrap(), b"existing");
        assert!(!stage_path.exists());
    }

    #[test]
    fn office_discards_an_unpublished_stage_without_delete_on_close() {
        let directory = Sandbox::new();
        let stage_path = directory.0.join("stage.tmp");
        let sibling = directory.0.join("Existing.xlsx");
        fs::write(&sibling, b"existing").unwrap();
        // Do not arm automatic cleanup at open; exercise Staged::drop itself.
        let file = OpenOptions::new()
            .access_mode(GENERIC_WRITE | DELETE)
            .create_new(true)
            .write(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&stage_path)
            .unwrap();
        let mut staged = Staged {
            file,
            published: false,
        };
        staged.file.write_all(b"unpublished").unwrap();
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 2);
        drop(staged);
        assert!(!stage_path.try_exists().unwrap());
        assert_eq!(fs::read(&sibling).unwrap(), b"existing");
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 1);
    }

    #[test]
    fn office_stage_is_delete_on_close_and_rejects_non_leaf_names() {
        let directory = Sandbox::new();
        let stage_path = directory.0.join("stage.tmp");
        let mut staged = Staged::new(&stage_path).unwrap();
        staged.file.write_all(b"unpublished").unwrap();
        for name in [
            "../outside.xlsx",
            "sub/other.xlsx",
            r"sub\other.xlsx",
            "file.xlsx:stream",
        ] {
            assert_eq!(
                staged.publish(name).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
        }
        drop(staged);
        assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);
    }
}
