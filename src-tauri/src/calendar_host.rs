//! Built-in, read-only Calendar plugin. Host gates are independent of renderer state.
use super::{operation, review, trusted, Host, NativeOperationLease};
use crate::{
    calendar_api::{Api, Data},
    calendar_contract::{Mode, Range},
    calendar_session::{Intent, Reply, Session, Status},
    google_auth_host::{self, Consent},
    google_oauth::{self, cancellable},
};
use serde_json::json;
use std::{sync::MutexGuard, time::Instant};
use tauri::{State, WebviewWindow};

fn lock(host: &Host) -> Result<MutexGuard<'_, Session>, String> {
    host.calendar
        .lock()
        .map_err(|_| "calendar_service_unavailable".into())
}
fn available() -> bool {
    cfg!(feature = "calendar-preview")
        && cfg!(windows)
        && std::env::var_os("ASTER_DISABLE_LIVE").is_none()
}
#[tauri::command]
pub(crate) fn get_calendar_status(
    window: WebviewWindow,
    host: State<'_, Host>,
) -> Result<Status, String> {
    trusted(&window)?;
    let mut session = lock(&host)?;
    if !available() {
        session.disconnect();
        return Ok(Status::Unavailable);
    }
    Ok(session.status(Instant::now()))
}
#[tauri::command]
pub(crate) async fn calendar_action(
    window: WebviewWindow,
    host: State<'_, Host>,
    input: Intent,
) -> Result<Reply, String> {
    trusted(&window)?;
    if matches!(&input, Intent::Disconnect {}) {
        lock(&host)?.disconnect();
        return Ok(Reply::Status {
            status: if available() {
                Status::Disconnected
            } else {
                Status::Unavailable
            },
        });
    }
    if !available() {
        return Err("connector_preview_disabled".into());
    }
    let guard = host.enter_native_dialog()?;
    host.idle()?;
    match input {
        Intent::Connect { mode } => connect(&window, &host, &guard, mode).await,
        Intent::Query { from, to } => query(&window, &host, &guard, Range::new(&from, &to)?).await,
        Intent::Disconnect {} => Err("calendar_contract_invalid".into()),
    }
}
async fn connect(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    mode: Mode,
) -> Result<Reply, String> {
    let cancellation = lock(host)?.begin(mode, Instant::now())?;
    let outcome:Result<Reply,String>=async {
        let (client,flow)=google_auth_host::prepare(window,guard,&cancellation,Consent{
            operation:match mode {Mode::Agenda=>"Connect Google Calendar agenda (read-only)",Mode::Availability=>"Connect Google Calendar availability (read-only)"},
            scope:mode.scope(),
            resources:match mode {Mode::Agenda=>&[crate::calendar_contract::EVENTS],Mode::Availability=>&[crate::calendar_contract::FREEBUSY]},
            effect:"Open Google consent for the account you select. Google grants the displayed read-only scope; Aster restricts its requests further to the primary calendar in this session. Each query requires its own Windows review. No events are changed or sent to an AI model.",
        }).await?;
        trusted(window)?; host.idle()?;
        if !available(){return Err("connector_preview_disabled".into());}
        let pending=lock(host)?.check_connect(&cancellation,mode,Instant::now())?;
        let deadline=flow.expires().min(pending);
        let url=flow.url(&client.client_id,mode.scope())?;
        google_auth_host::open_browser(window,url,deadline,&cancellation).await?;
        let (token,started)=cancellable(&cancellation,async {
            tokio::time::timeout_at(deadline.into(),async {
                let proof=flow.wait().await?;
                let started=Instant::now();
                let api=Api::new()?;
                let token=google_oauth::exchange(api.http(),&client,&proof,mode.scope()).await?;
                Ok((token,started))
            }).await.map_err(|_|"google_sign_in_expired")?
        }).await?;
        trusted(window)?; host.idle()?;
        if !available(){return Err("connector_preview_disabled".into());}
        let status=lock(host)?.finish_connect(&cancellation,mode,token,started,Instant::now())?;
        Ok(Reply::Status{status})
    }.await;
    if outcome.is_err() {
        lock(host)?.abort_connect(&cancellation, mode, Instant::now());
    }
    outcome
}
async fn query(
    window: &WebviewWindow,
    host: &Host,
    guard: &NativeOperationLease,
    range: Range,
) -> Result<Reply, String> {
    let (mode, cancellation) = lock(host)?.access(Instant::now())?;
    let proposal=operation(json!({
        "operation":mode.operation(),"scope":mode.scope(),"destination":mode.endpoint(),"calendar":"primary (current Google session)",
        "timeMin":range.from,"timeMax":range.to,"timeZone":"UTC",
        "effect":"Read the exact date range from Google and display limited results in this panel only. No calendar mutation, model disclosure or automatic retry."
    }))?.with_request_cancellation(cancellation.clone());
    if !review(window, proposal, guard).await? {
        return Err("cancelled".into());
    }
    trusted(window)?;
    host.idle()?;
    if !available() {
        return Err("connector_preview_disabled".into());
    }
    let (token, deadline) = lock(host)?.read_token(&cancellation, mode, Instant::now())?;
    let api = Api::new()?;
    let result = cancellable(&cancellation, async {
        tokio::time::timeout_at(deadline.into(), api.query(mode, &range, &token))
            .await
            .map_err(|_| "google_sign_in_expired")?
    })
    .await;
    let mut state = lock(host)?;
    state.finish_read(&cancellation, mode, Instant::now())?;
    if matches!(&result, Err("calendar_token_rejected")) {
        state.reject_token(&cancellation, mode, Instant::now());
    }
    match result? {
        Data::Agenda(agenda) => Ok(Reply::Agenda { agenda }),
        Data::Availability(busy) => Ok(Reply::Availability { busy }),
    }
}
