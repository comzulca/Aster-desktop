use super::{operation, review, trusted, Host, NativeOperationLease};
use crate::outlook_email::{self, cancellable, Graph, Intent, Reply, Status};
use crate::outlook_session::Session;
use serde_json::json;
use std::sync::MutexGuard;
use std::time::Instant;
use tauri::{State, WebviewWindow};

fn lock(host: &Host) -> Result<MutexGuard<'_, Session>, String> {
    host.outlook
        .lock()
        .map_err(|_| "outlook_unavailable".into())
}

fn live_allowed() -> Result<(), String> {
    if !crate::addon_profiles::LIVE_CONNECTORS {
        return Err("connector_preview_disabled".into());
    }
    if !cfg!(windows) || std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
        return Err("outlook_unavailable".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_outlook_email_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Status, String> {
    trusted(&window)?;
    live_allowed()?;
    Ok(lock(&host)?.status(Instant::now()))
}

#[tauri::command]
pub(crate) async fn outlook_email_action(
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
    live_allowed()?;
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    match input {
        Intent::Connect { client_id } => connect(&window, &host, &guard, client_id).await,
        Intent::CheckSignIn {} => check_sign_in(&host).await,
        Intent::Inbox {} => list(&window, &host, &guard, None).await,
        Intent::Search { query } => {
            list(
                &window,
                &host,
                &guard,
                Some(outlook_email::search_phrase(&query)?),
            )
            .await
        }
        Intent::Read { list_id, index } => read(&host, &list_id, index).await,
        Intent::Disconnect {} => unreachable!("disconnection is handled before the native gate"),
    }
}

async fn connect(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    client_id: String,
) -> Result<Reply, String> {
    let client_id = outlook_email::client_id(client_id)?;
    let cancellation = lock(host)?.begin(Instant::now())?;
    let document = operation(json!({
        "operation": "Connect Outlook_Email",
        "applicationClientId": client_id,
        "scope": outlook_email::GRAPH_SCOPE,
        "destinations": [outlook_email::DEVICE_ENDPOINT, outlook_email::TOKEN_ENDPOINT, outlook_email::GRAPH_ROOT],
        "effect": "Begin Microsoft device sign-in. After consenting at Microsoft, Aster can read the signed-in Outlook account for this session only. Each mailbox search has its own review. Email stays in the Outlook_Email view."
    }))?.with_request_cancellation(cancellation.clone());
    if !review(window, document, guard).await? {
        return Err("cancelled".into());
    }
    let started = Instant::now();
    lock(host)?.current(&cancellation, started)?;
    let graph = Graph::new()?;
    let device = cancellable(&cancellation, graph.device(&client_id)).await?;
    let status =
        lock(host)?.accept_device(&cancellation, client_id, device, started, Instant::now())?;
    Ok(Reply::Status { status })
}

async fn check_sign_in(host: &Host) -> Result<Reply, String> {
    let graph = Graph::new()?;
    let started = Instant::now();
    let check = lock(host)?.check_sign_in(started)?;
    let outcome = cancellable(
        &check.cancellation,
        graph.poll(&check.client_id, &check.device),
    )
    .await;
    let status =
        lock(host)?.accept_sign_in(&check.cancellation, outcome, started, Instant::now())?;
    Ok(Reply::Status { status })
}

async fn list(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    query: Option<&str>,
) -> Result<Reply, String> {
    let access = lock(host)?.mail_access(Instant::now())?;
    if let Some(query) = query {
        let document = operation(json!({
            "operation": "Search the signed-in Outlook mailbox",
            "destination": format!("{}/messages", outlook_email::GRAPH_ROOT),
            "query": query,
            "limit": outlook_email::PAGE_SIZE,
            "effect": "Send this search phrase to Microsoft Graph and display the first page of results in Outlook_Email."
        }))?.with_request_cancellation(access.cancellation.clone());
        if !review(window, document, guard).await? {
            return Err("cancelled".into());
        }
    }
    {
        let mut state = lock(host)?;
        state.current(&access.cancellation, Instant::now())?;
        state.clear_selection();
    }
    let graph = Graph::new()?;
    let outcome = cancellable(
        &access.cancellation,
        graph.list(query, &access.token.access_token),
    )
    .await;
    let mut state = lock(host)?;
    let page = state.finish_mail(&access.cancellation, outcome, Instant::now())?;
    Ok(state.publish(page)?)
}

async fn read(host: &Host, list_id: &str, index: usize) -> Result<Reply, String> {
    let (access, id) = {
        let mut state = lock(host)?;
        let access = state.mail_access(Instant::now())?;
        (access, state.select_message(list_id, index)?)
    };
    let graph = Graph::new()?;
    let outcome = cancellable(
        &access.cancellation,
        graph.message(&id, &access.token.access_token),
    )
    .await;
    let message = lock(host)?.finish_mail(&access.cancellation, outcome, Instant::now())?;
    Ok(Reply::Message { message })
}
