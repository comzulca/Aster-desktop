//! Installer-only prerequisite check. No navigation, app IPC or real profile.
use std::ffi::OsString;

pub(crate) fn requested(mut args: impl Iterator<Item = OsString>) -> bool {
    args.next()
        .is_some_and(|arg| arg == "--aster-webview2-preflight")
        && args.next().is_none()
}

fn stable_version(version: &str) -> bool {
    let mut parts = version.split('.');
    let valid_number = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|byte| byte.is_ascii_digit())
            && part.parse::<u16>().is_ok()
    };
    (0..4).all(|_| parts.next().is_some_and(valid_number))
        && parts.next().is_none()
        && version != "0.0.0.0"
}

#[cfg(windows)]
mod native {
    use std::{
        os::windows::ffi::{OsStrExt, OsStringExt},
        path::{Path, PathBuf},
        ptr::null_mut,
        sync::mpsc,
        time::Duration,
    };
    use webview2_com::{
        CoTaskMemPWSTR, CoreWebView2EnvironmentOptions,
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Environment,
            ICoreWebView2EnvironmentOptions, ICoreWebView2Settings4,
            COREWEBVIEW2_RELEASE_CHANNELS_STABLE,
        },
    };
    use windows::{
        core::{w, Error, Interface, BOOL, PCWSTR, PWSTR},
        Win32::{
            Foundation::{E_POINTER, HWND},
            UI::Shell::{
                FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
                SHGetKnownFolderPath, KF_FLAG_DEFAULT,
            },
        },
    };
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
    };

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    struct ProbeWindow(HWND);
    impl Drop for ProbeWindow {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.0 .0) };
        }
    }

    fn evergreen_process(pid: u32, version: &str) -> bool {
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return false;
        }
        let mut image = [0u16; 32_768];
        let mut length = image.len() as u32;
        let ok = unsafe {
            let result = QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut length);
            CloseHandle(process);
            result != 0
        };
        if !ok || length == 0 || length as usize >= image.len() {
            return false;
        }
        let actual = PathBuf::from(std::ffi::OsString::from_wide(&image[..length as usize]));
        let Ok(actual) = actual.canonicalize() else {
            return false;
        };
        // Browser policies can override release channel and executable folder.
        // Do not accept a controller backed by a preview or Fixed Version path.
        [
            FOLDERID_ProgramFilesX86,
            FOLDERID_ProgramFiles,
            FOLDERID_LocalAppData,
        ]
        .iter()
        .filter_map(|id| unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok())
        .map(CoTaskMemPWSTR::from)
        .map(|root| PathBuf::from(root.to_string()))
        .filter(|root| root.is_absolute())
        .filter_map(|root| {
            root.join(r"Microsoft\EdgeWebView\Application")
                .join(version)
                .join("msedgewebview2.exe")
                .canonicalize()
                .ok()
        })
        .any(|expected| {
            expected
                .as_os_str()
                .eq_ignore_ascii_case(actual.as_os_str())
        })
    }

    fn runtime(profile: &Path) -> Result<(), i32> {
        if unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } < 0 {
            return Err(12);
        }
        let _apartment = Apartment;
        let profile_utf16: Vec<_> = profile.as_os_str().encode_wide().chain(Some(0)).collect();
        let options = CoreWebView2EnvironmentOptions::default();
        // Accept Evergreen only, never a browser preview channel.
        unsafe { options.set_release_channels(COREWEBVIEW2_RELEASE_CHANNELS_STABLE) };
        let options: ICoreWebView2EnvironmentOptions = options.into();

        let (send, receive) = mpsc::channel::<ICoreWebView2Environment>();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                CreateCoreWebView2EnvironmentWithOptions(
                    PCWSTR::null(),
                    PCWSTR(profile_utf16.as_ptr()),
                    &options,
                    &handler,
                )
                .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |status, environment| {
                status?;
                send.send(environment.ok_or_else(|| Error::from(E_POINTER))?)
                    .map_err(|_| Error::from(E_POINTER))
            }),
        )
        .map_err(|_| 13)?;
        let environment = receive.try_recv().map_err(|_| 13)?;

        // Microsoft appends the channel name for preview browser channels.
        let mut version = PWSTR::null();
        let status = unsafe { environment.BrowserVersionString(&mut version) };
        let version = CoTaskMemPWSTR::from(version).to_string();
        if status.is_err() || !super::stable_version(&version) {
            return Err(14);
        }

        let parent = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC").as_ptr(),
                PCWSTR::null().as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            )
        };
        if parent.is_null() {
            return Err(15);
        }
        let parent = ProbeWindow(HWND(parent));
        let handle = parent.0;
        let (send, receive) = mpsc::channel();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe {
                environment
                    .CreateCoreWebView2Controller(handle, &handler)
                    .map_err(webview2_com::Error::WindowsError)
            }),
            Box::new(move |status, controller| {
                status?;
                send.send(controller.ok_or_else(|| Error::from(E_POINTER))?)
                    .map_err(|_| Error::from(E_POINTER))
            }),
        )
        .map_err(|_| 16)?;
        let controller = receive.try_recv().map_err(|_| 16)?;
        let verified = (|| unsafe {
            let core = controller.CoreWebView2()?;
            let mut pid = 0;
            core.BrowserProcessId(&mut pid)?;
            let settings = core.Settings()?.cast::<ICoreWebView2Settings4>()?;
            settings.SetIsGeneralAutofillEnabled(false)?;
            settings.SetIsPasswordAutosaveEnabled(false)?;
            let (mut autofill, mut autosave) = (BOOL(1), BOOL(1));
            settings.IsGeneralAutofillEnabled(&mut autofill)?;
            settings.IsPasswordAutosaveEnabled(&mut autosave)?;
            windows::core::Result::Ok(
                !autofill.as_bool() && !autosave.as_bool() && evergreen_process(pid, &version),
            )
        })();
        unsafe { controller.Close() }.map_err(|_| 16)?;
        if matches!(verified, Ok(true)) {
            Ok(())
        } else {
            Err(17)
        }
    }

    pub(super) fn run() -> i32 {
        let Ok(executable) = std::env::current_exe() else {
            return 11;
        };
        let Some(parent) = executable.parent() else {
            return 11;
        };
        if executable.file_name().and_then(std::ffi::OsStr::to_str)
            != Some("aster-webview2-preflight.exe")
        {
            return 11;
        }
        // Prevent a configured Fixed Version, preview channel or another profile
        // from silently satisfying this narrowly defined Evergreen preflight.
        for (name, _) in std::env::vars_os() {
            if name
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("WEBVIEW2_")
                && !name
                    .to_string_lossy()
                    .eq_ignore_ascii_case("WEBVIEW2_DEFAULT_BACKGROUND_COLOR")
            {
                return 18;
            }
        }
        let profile = parent.join("aster-webview2-probe-data");
        if std::fs::create_dir(&profile).is_err() {
            return 11;
        }
        // Scope the profile to NSIS's new temporary directory, including when
        // the loader would otherwise use a registered user-data override.
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &profile);
        // The loader pumps a native STA message loop; bound a stalled vendor
        // callback even if no more messages arrive. Setup owns temporary cleanup.
        if std::thread::Builder::new()
            .spawn(|| {
                std::thread::sleep(Duration::from_secs(30));
                std::process::exit(19);
            })
            .is_err()
        {
            return 11;
        }
        runtime(&profile).err().unwrap_or(0)
    }
}

#[cfg(windows)]
pub(crate) fn run() -> i32 {
    native::run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_is_an_exact_single_argument() {
        assert!(requested(
            [OsString::from("--aster-webview2-preflight")].into_iter()
        ));
        assert!(!requested(
            [
                OsString::from("--aster-webview2-preflight"),
                OsString::from("extra")
            ]
            .into_iter()
        ));
        assert!(!requested(
            [OsString::from("--aster-review-fixture")].into_iter()
        ));
        assert!(!requested(std::iter::empty()));
    }

    #[test]
    fn only_nonempty_stable_version_shapes_are_accepted() {
        assert!(stable_version("158.0.4370.45"));
        for rejected in [
            "",
            "0.0.0.0",
            "158.0.4370.45 beta",
            "158.0.4370.45 dev",
            "158.0.4370.45 canary",
            "158.0.4370",
            "158.0.4370.45.1",
            "+1.0.0.0",
            "158.0.4370.65536",
        ] {
            assert!(!stable_version(rejected));
        }
    }
}
