use super::{operation, review, trusted, Host, NativeOperationLease};
use crate::{
    drive_api::{self, Api, Filter},
    drive_session::{Intent, Navigation, Reply, Session, Status},
    google_auth_host::{self, Consent},
    google_oauth::{self, cancellable, Cancellation, DesktopClient, Flow},
};
use serde_json::json;
use std::{
    sync::{Arc, MutexGuard},
    time::Instant,
};
use tauri::{AppHandle, Manager, State, WebviewWindow};

fn lock(host: &Host) -> Result<MutexGuard<'_, Session>, String> {
    host.drive
        .lock()
        .map_err(|_| "drive_service_unavailable".into())
}

fn available() -> Result<(), String> {
    if !crate::addon_profiles::LIVE_CONNECTORS {
        return Err("connector_preview_disabled".into());
    }
    if !cfg!(windows) || std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
        return Err("drive_host_unavailable".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_drive_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Status, String> {
    trusted(&window)?;
    available()?;
    Ok(lock(&host)?.status(Instant::now()))
}

#[tauri::command]
pub(crate) async fn drive_action(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: Intent,
) -> Result<Reply, String> {
    trusted(&window)?;
    if matches!(input, Intent::Disconnect {}) {
        lock(&host)?.disconnect();
        return Ok(Reply::Status {
            status: Status::Disconnected,
        });
    }
    available()?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    let input = match input {
        Intent::Connect {} => return connect(&window, &host, &guard).await,
        Intent::Preview { list_id, index } => {
            return preview(&window, &host, &guard, &list_id, index).await
        }
        other => other,
    };
    let (navigation, cancellation, token) = {
        let mut state = lock(&host)?;
        let (cancellation, token) = state.access(Instant::now())?;
        let navigation = match &input {
            Intent::MyDrive {} => state.root(),
            Intent::Search { query } => state.search(query)?,
            Intent::OpenFolder { list_id, index } => state.folder(list_id, *index)?,
            Intent::Up { list_id } => state.up(list_id)?,
            Intent::Next { list_id } => state.turn(list_id, true)?,
            Intent::Previous { list_id } => state.turn(list_id, false)?,
            _ => return Err("drive_contract_invalid".into()),
        };
        (navigation, cancellation, token)
    };
    if matches!(input, Intent::Search { .. }) {
        let Filter::Filename(query) = &navigation.filter else {
            return Err("drive_contract_invalid".into());
        };
        let proposal = operation(json!({
            "operation": "Search Google Drive by filename prefix",
            "destination": drive_api::FILES,
            "query": query,
            "effect": "Send this filename prefix to Google Drive in the signed-in account and list matching file metadata."
        }))?.with_request_cancellation(cancellation.clone());
        if !review(&window, proposal, &guard).await? {
            return Err("cancelled".into());
        }
    }
    list(&host, navigation, cancellation, token).await
}

async fn connect(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
) -> Result<Reply, String> {
    let cancellation = lock(host)?.begin(Instant::now())?;
    let (client, flow) = google_auth_host::prepare(window, guard, &cancellation, Consent {
        operation: "Connect Google Drive",
        scope: drive_api::SCOPE,
        resources: &[drive_api::ABOUT, drive_api::FILES],
        effect: "Open Google consent in your browser. Aster can then identify the signed-in account and read Drive metadata for this session. Searches and text previews have their own reviews.",
    }).await?;
    let url = flow.url(&client.client_id, drive_api::SCOPE)?;
    let deadline = flow.expires();
    let status = lock(host)?.wait_for_browser(&cancellation, deadline, Instant::now())?;
    if let Err(error) = google_auth_host::open_browser(window, url, deadline, &cancellation).await {
        let mut state = lock(host)?;
        if state.current(&cancellation, Instant::now()).is_ok() {
            state.disconnect();
        }
        return Err(error);
    }
    spawn_exchange(window.app_handle().clone(), cancellation, flow, client);
    Ok(Reply::Status { status })
}

fn spawn_exchange(app: AppHandle, cancellation: Cancellation, flow: Flow, client: DesktopClient) {
    tauri::async_runtime::spawn(async move {
        let deadline = flow.expires();
        let mut started = Instant::now();
        let result = cancellable(&cancellation, async {
            tokio::time::timeout_at(deadline.into(), async {
                let proof = flow.wait().await?;
                started = Instant::now();
                let api = Api::new()?;
                let token =
                    google_oauth::exchange(api.http(), &client, &proof, drive_api::SCOPE).await?;
                let account = api.account(&token).await?;
                Ok((token, account))
            })
            .await
            .map_err(|_| "google_sign_in_expired")?
        })
        .await;
        if let Some(host) = app.try_state::<Host>() {
            if let Ok(mut state) = lock(&host) {
                let _ = state.finish_sign_in(&cancellation, result, started, Instant::now());
            }
        }
    });
}

async fn list(
    host: &Host,
    navigation: Navigation,
    cancellation: Cancellation,
    token: Arc<google_oauth::Token>,
) -> Result<Reply, String> {
    lock(host)?.current(&cancellation, Instant::now())?;
    let api = Api::new()?;
    let result = cancellable(
        &cancellation,
        api.list(&token, &navigation.filter, navigation.cursor()),
    )
    .await;
    let mut state = lock(host)?;
    let page = state.finish_read(&cancellation, result, Instant::now())?;
    Ok(state.publish(navigation, page)?)
}

async fn preview(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    list_id: &str,
    index: usize,
) -> Result<Reply, String> {
    let (file, cancellation, token) = {
        let mut state = lock(host)?;
        let (cancellation, token) = state.access(Instant::now())?;
        (state.file(list_id, index)?, cancellation, token)
    };
    let proposal = operation(json!({
        "operation": "Read a Google Drive text preview",
        "destination": drive_api::FILES,
        "fileName": file.summary.name,
        "fileId": file.id,
        "mimeType": file.summary.mime_type,
        "effect": "Read at most 256 KiB into Aster and show the result as text in this connector."
    }))?
    .with_request_cancellation(cancellation.clone());
    if !review(window, proposal, guard).await? {
        return Err("cancelled".into());
    }
    lock(host)?.current(&cancellation, Instant::now())?;
    let api = Api::new()?;
    let result = cancellable(&cancellation, api.preview(&token, file)).await;
    let preview = lock(host)?.finish_read(&cancellation, result, Instant::now())?;
    Ok(Reply::Preview { preview })
}
