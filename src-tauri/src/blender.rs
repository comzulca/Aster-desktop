//! Local, user-reviewed Blender factory-scene preview. No model tool surface.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;

const SCRIPT: &str = include_str!("blender_preview.py");
const MAX_PNG: usize = 256 * 1024;
#[cfg(any(windows, test))]
const VERSIONS: [&str; 3] = ["5.3", "5.2", "4.5"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    installation: String,
    png_base64: String,
}

pub(crate) fn installation() -> Result<PathBuf, &'static str> {
    #[cfg(windows)]
    {
        use webview2_com::CoTaskMemPWSTR;
        use windows::Win32::UI::Shell::{
            FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
        };
        let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }
            .map_err(|_| "blender_missing")?;
        discover(&PathBuf::from(CoTaskMemPWSTR::from(folder).to_string())).ok_or("blender_missing")
    }
    #[cfg(not(windows))]
    Err("unsupported_platform")
}

#[cfg(any(windows, test))]
fn discover(root: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    VERSIONS.iter().find_map(|v| {
        let path = root
            .join("Blender Foundation")
            .join(format!("Blender {v}"))
            .join("blender.exe");
        // Compare canonical names with the expected absolute path under Program Files.
        (path.canonicalize().ok()? == path && path.is_file()).then_some(path)
    })
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn render(expected: &Path) -> Result<Preview, &'static str> {
    // Production must revalidate the exact native-reviewed installation.
    // Only the non-Windows synthetic test can use its explicit fixture binary.
    #[cfg(any(windows, not(test)))]
    if installation()?.as_path() != expected {
        return Err("blender_changed");
    }
    let id = crate::private_store::new_id().map_err(|_| "blender_workspace")?;
    let path = std::env::temp_dir().join(format!("aster-blender-{id}"));
    std::fs::create_dir(&path).map_err(|_| "blender_workspace")?;
    let scratch = Scratch(path);
    let mut command = Command::new(expected);
    command.env_clear();
    for name in ["SystemRoot", "WINDIR"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    for name in [
        "TEMP",
        "TMP",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "BLENDER_USER_RESOURCES",
    ] {
        command.env(name, &scratch.0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    command
        .current_dir(&scratch.0)
        .args([
            "-b",
            "--factory-startup",
            "--disable-autoexec",
            "--offline-mode",
            "-t",
            "2",
            "--python-exit-code",
            "1",
            "--python-expr",
            SCRIPT,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "blender_launch")?;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("blender_failed"),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(80)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if other.is_err() {
                    "blender_failed"
                } else {
                    "blender_timeout"
                });
            }
        }
    }
    let bytes = read_preview(&scratch.0.join("preview.png"))?;
    if !preview_header(&bytes) {
        return Err("blender_output");
    }
    Ok(Preview {
        installation: expected
            .parent()
            .and_then(Path::file_name)
            .and_then(|p| p.to_str())
            .ok_or("blender_changed")?
            .to_owned(),
        png_base64: STANDARD.encode(bytes),
    })
}

fn read_preview(path: &Path) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    // The non-Windows branch is only used by the local synthetic test.
    #[cfg(not(windows))]
    if !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
        return Err("blender_output");
    }

    let file = options.open(path).map_err(|_| "blender_output")?;
    let metadata = file.metadata().map_err(|_| "blender_output")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err("blender_output");
        }
    }
    if !metadata.is_file() || metadata.len() > MAX_PNG as u64 {
        return Err("blender_output");
    }
    let mut bytes = Vec::new();
    file.take((MAX_PNG + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "blender_output")?;
    Ok(bytes)
}

// Check bounded container framing without decompressing pixels in the host.
// The renderer must still successfully decode before showing a success receipt.
fn preview_header(bytes: &[u8]) -> bool {
    const PREFIX: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\x40\0\0\0\xb4\x08\x02\0\0\0";
    if bytes.len() > MAX_PNG || !bytes.starts_with(PREFIX) {
        return false;
    }
    let Some(mut chunks) = bytes.get(33..) else {
        return false;
    };
    let mut has_data = false;
    while let [a, b, c, d, kind @ ..] = chunks {
        let length = u32::from_be_bytes([*a, *b, *c, *d]) as usize;
        let Some(end) = length.checked_add(12).filter(|end| *end <= chunks.len()) else {
            return false;
        };
        match kind.get(..4) {
            Some(b"IDAT") => has_data |= length > 0,
            Some(b"IEND") => return has_data && chunks == b"\0\0\0\0IEND\xae\x42\x60\x82",
            Some(b"IHDR" | b"acTL" | b"fcTL" | b"fdAT") => return false,
            _ => {}
        }
        chunks = &chunks[end..];
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an explicit Blender executable for the synthetic render"]
    fn real_factory_scene() {
        let path = std::env::var_os("ASTER_TEST_BLENDER").expect("set the test executable");
        #[cfg(windows)]
        let preview = {
            let actual = installation().expect("discover a standard Blender installation");
            assert_eq!(actual, Path::new(&path).canonicalize().unwrap());
            render(&actual).expect("render with the approved installation")
        };
        #[cfg(not(windows))]
        let preview = render(Path::new(&path)).expect("render the factory scene");
        let bytes = STANDARD.decode(preview.png_base64).unwrap();
        assert!(preview_header(&bytes));
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        decoder.set_limits(png::Limits { bytes: 512 * 1024 });
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let output = reader.next_frame(&mut pixels).unwrap();
        reader.finish().unwrap();
        assert_eq!((output.width, output.height), (320, 180));
    }

    #[test]
    fn rejects_missing_installation_and_non_preview_data() {
        assert!(discover(Path::new("missing-blender-installation")).is_none());
        assert!(!preview_header(b"preview.png"));
        assert!(!preview_header(&vec![0; MAX_PNG + 1]));
    }

    #[test]
    fn preview_requires_image_data_and_exact_container_boundaries() {
        let header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\x40\0\0\0\xb4\x08\x02\0\0\0\0\0\0\0";
        let end = b"\0\0\0\0IEND\xae\x42\x60\x82";
        // Synthetic framing only; this IDAT is not a compressed image.
        let data = b"\0\0\0\x01IDATX\0\0\0\0";
        assert!(!preview_header(&[&header[..], end].concat()));
        assert!(preview_header(&[&header[..], data, end].concat()));
        assert!(!preview_header(&[&header[..], &data[..7], end].concat()));
        assert!(!preview_header(
            &[&header[..], data, end, b"extra"].concat()
        ));
        assert!(!preview_header(
            &[&header[..], b"\xff\xff\xff\xffIDAT", end].concat()
        ));
        assert!(!preview_header(
            &[&header[..], b"\0\0\0\0acTL\0\0\0\0", data, end].concat()
        ));
    }

    #[test]
    fn preview_read_is_bounded_to_regular_files() {
        let id = crate::private_store::new_id().unwrap();
        let dir = std::env::temp_dir().join(format!("aster-blender-file-test-{id}"));
        std::fs::create_dir(&dir).unwrap();
        let scratch = Scratch(dir);
        let file = scratch.0.join("preview.png");
        assert_eq!(read_preview(&file), Err("blender_output"));
        assert_eq!(read_preview(&scratch.0), Err("blender_output"));
        std::fs::write(&file, b"synthetic").unwrap();
        assert_eq!(read_preview(&file), Ok(b"synthetic".to_vec()));
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_len((MAX_PNG + 1) as u64)
            .unwrap();
        assert_eq!(read_preview(&file), Err("blender_output"));
    }
}
