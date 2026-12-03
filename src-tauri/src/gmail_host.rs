use super::{operation, review, trusted, Host, NativeOperationLease};
use crate::gmail_api::{self, Api};
use crate::gmail_session::{cancellable, Cancellation, Intent, Reply, Session, Status};
use crate::google_auth_host::{self, Consent};
use crate::google_oauth::{DesktopClient, Flow};
use serde_json::json;
use std::{
    sync::MutexGuard,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State, WebviewWindow};

fn lock(host: &Host) -> Result<MutexGuard<'_, Session>, String> {
    host.gmail.lock().map_err(|_| "gmail_unavailable".into())
}

fn sign_in_error(error: String) -> String {
    if error.starts_with("google_") {
        gmail_api::oauth_error(&error).into()
    } else {
        error
    }
}

fn available() -> Result<(), String> {
    if !crate::addon_profiles::LIVE_CONNECTORS {
        return Err("connector_preview_disabled".into());
    }
    if !cfg!(windows) || std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
        return Err("gmail_host_unavailable".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_gmail_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Status, String> {
    trusted(&window)?;
    available()?;
    Ok(lock(&host)?.status(Instant::now()))
}

#[tauri::command]
pub(crate) async fn gmail_action(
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
    match input {
        Intent::Connect {} => connect(&window, &host, &guard).await,
        Intent::Inbox {} => list(&window, &host, &guard, None).await,
        Intent::Search { query } => {
            list(
                &window,
                &host,
                &guard,
                Some(gmail_api::search_query(&query)?),
            )
            .await
        }
        Intent::Read { list_id, index } => read(&host, &list_id, index).await,
        Intent::Disconnect {} => unreachable!("handled before the native lease"),
    }
}

async fn connect(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
) -> Result<Reply, String> {
    let cancellation = lock(host)?.begin(Instant::now())?;
    let (client, flow) = google_auth_host::prepare(window, guard, &cancellation, Consent {
        operation: "Connect Gmail",
        scope: gmail_api::SCOPE,
        resources: &[gmail_api::MESSAGES],
        effect: "Open Google in your browser and wait on a temporary localhost port for sign-in. Aster can then read the signed-in mailbox for this session. Each search needs separate review.",
    }).await.map_err(sign_in_error)?;
    let url = flow
        .url(&client.client_id, gmail_api::SCOPE)
        .map_err(gmail_api::oauth_error)?;
    let deadline = flow.expires();
    let status = lock(host)?.wait_for_browser(&cancellation, deadline, Instant::now())?;
    if let Err(error) = google_auth_host::open_browser(window, url, deadline, &cancellation).await {
        let mut session = lock(host)?;
        if session.current(&cancellation, Instant::now()).is_ok() {
            session.disconnect();
        }
        return Err(sign_in_error(error));
    }
    spawn_exchange(window.app_handle().clone(), cancellation, flow, client);
    Ok(Reply::Status { status })
}

fn spawn_exchange(app: AppHandle, cancellation: Cancellation, flow: Flow, client: DesktopClient) {
    tauri::async_runtime::spawn(async move {
        let deadline = flow.expires();
        let mut exchange_started = Instant::now();
        let result = cancellable(&cancellation, async {
            tokio::time::timeout_at(deadline.into(), async {
                let exchange = flow.wait().await.map_err(gmail_api::oauth_error)?;
                exchange_started = Instant::now();
                Api::new()?.exchange(&client, &exchange).await
            })
            .await
            .map_err(|_| "gmail_sign_in_expired")?
        })
        .await;
        if let Some(host) = app.try_state::<Host>() {
            if let Ok(mut session) = lock(&host) {
                let _ =
                    session.finish_sign_in(&cancellation, result, exchange_started, Instant::now());
            }
        }
    });
}

async fn list(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    query: Option<&str>,
) -> Result<Reply, String> {
    let (cancellation, token) = lock(host)?.access(Instant::now())?;
    if let Some(query) = query {
        let proposal = operation(json!({
            "operation": "Search the signed-in Gmail mailbox",
            "destination": gmail_api::MESSAGES,
            "query": query,
            "limit": gmail_api::PAGE_SIZE,
            "effect": "Send this search to Google and show the first page of message metadata in Gmail."
        }))?.with_request_cancellation(cancellation.clone());
        if !review(window, proposal, guard).await? {
            return Err("cancelled".into());
        }
    }
    {
        let mut session = lock(host)?;
        session.current(&cancellation, Instant::now())?;
        session.clear_selection();
    }
    let api = Api::new()?;
    let outcome = cancellable(&cancellation, async {
        tokio::time::timeout(Duration::from_secs(25), api.list(query, &token))
            .await
            .map_err(|_| "gmail_unavailable")?
    })
    .await;
    let mut session = lock(host)?;
    let page = session.finish_read(&cancellation, outcome, Instant::now())?;
    Ok(session.publish(page)?)
}

async fn read(host: &Host, list_id: &str, index: usize) -> Result<Reply, String> {
    let (cancellation, token, id) = {
        let mut session = lock(host)?;
        let (cancellation, token) = session.access(Instant::now())?;
        (cancellation, token, session.select(list_id, index)?)
    };
    let api = Api::new()?;
    let outcome = cancellable(&cancellation, api.read(&id, &token)).await;
    let message = lock(host)?.finish_read(&cancellation, outcome, Instant::now())?;
    Ok(Reply::Message { message })
}
