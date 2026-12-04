use super::{operation, review, NativeOperationLease};
use crate::google_oauth::{self, cancellable, Cancellation, DesktopClient, Flow};
use serde_json::json;
use std::time::Instant;
#[cfg(windows)]
use tauri::Manager;
use tauri::WebviewWindow;

pub(crate) struct Consent {
    pub(crate) operation: &'static str,
    pub(crate) scope: &'static str,
    pub(crate) resources: &'static [&'static str],
    pub(crate) effect: &'static str,
}

pub(crate) async fn prepare(
    window: &WebviewWindow,
    guard: &NativeOperationLease,
    cancellation: &Cancellation,
    consent: Consent,
) -> Result<(DesktopClient, Flow), String> {
    let client = select_client(window, guard).await?;
    if *cancellation.borrow() {
        return Err("google_cancelled".into());
    }
    let proposal = operation(json!({
        "operation": consent.operation,
        "clientId": client.client_id,
        "signIn": [google_oauth::AUTHORISE, google_oauth::TOKEN_ENDPOINT],
        "destinations": consent.resources,
        "scope": consent.scope,
        "effect": consent.effect,
    }))?
    .with_request_cancellation(cancellation.clone());
    if !review(window, proposal, guard).await? {
        return Err("cancelled".into());
    }
    let flow = cancellable(cancellation, Flow::start()).await?;
    Ok((client, flow))
}

#[cfg(windows)]
async fn select_client(
    window: &WebviewWindow,
    guard: &NativeOperationLease,
) -> Result<DesktopClient, String> {
    use tauri_plugin_dialog::DialogExt;

    super::owner(window)?;
    let window = window.clone();
    let worker_lease = guard.worker_lease();
    tauri::async_runtime::spawn_blocking(move || {
        let _worker_lease = worker_lease;
        let selected = window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Aster: select Google Desktop OAuth credentials")
            .add_filter("Google Desktop OAuth JSON", &["json"])
            .blocking_pick_file()
            .ok_or("cancelled")?;
        let path = selected.as_path().ok_or("google_client_file_invalid")?;
        if path
            .extension()
            .and_then(|value| value.to_str())
            .is_none_or(|value| !value.eq_ignore_ascii_case("json"))
        {
            return Err("google_client_file_invalid");
        }
        let bytes = crate::workspace::read_selected_attachment(path, google_oauth::MAX_CLIENT_FILE)
            .map_err(|_| "google_client_file_invalid")?;
        google_oauth::parse_client(&bytes)
    })
    .await
    .map_err(|_| "google_client_file_invalid")?
    .map_err(str::to_owned)
}

#[cfg(not(windows))]
async fn select_client(
    _: &WebviewWindow,
    _: &NativeOperationLease,
) -> Result<DesktopClient, String> {
    Err("google_host_unavailable".into())
}

#[cfg(windows)]
pub(crate) async fn open_browser(
    window: &WebviewWindow,
    url: reqwest::Url,
    deadline: Instant,
    cancellation: &Cancellation,
) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    use zeroize::Zeroizing;

    if url.scheme() != "https"
        || url.host_str() != Some("accounts.google.com")
        || url.port().is_some()
        || url.path() != "/o/oauth2/v2/auth"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err("google_contract_invalid".into());
    }
    let owner = super::owner(window)?;
    let cancellation = cancellation.clone();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            if *cancellation.borrow() || Instant::now() >= deadline {
                let _ = sender.send(Err("google_cancelled"));
                return;
            }
            let address = Zeroizing::new(
                url.as_str()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect::<Vec<_>>(),
            );
            let verb = [b'o' as u16, b'p' as u16, b'e' as u16, b'n' as u16, 0];
            // The only value supplied to the default protocol handler is the checked Google URL.
            let result = unsafe {
                ShellExecuteW(
                    owner as _,
                    verb.as_ptr(),
                    address.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            let _ = sender.send(if result as isize > 32 {
                Ok(())
            } else {
                Err("google_browser_unavailable")
            });
        })
        .map_err(|_| "google_browser_unavailable")?;
    tokio::time::timeout_at(deadline.into(), receiver)
        .await
        .map_err(|_| "google_sign_in_expired")?
        .map_err(|_| "google_browser_unavailable")?
        .map_err(str::to_owned)
}

#[cfg(not(windows))]
pub(crate) async fn open_browser(
    _: &WebviewWindow,
    _: reqwest::Url,
    _: Instant,
    _: &Cancellation,
) -> Result<(), String> {
    Err("google_host_unavailable".into())
}
