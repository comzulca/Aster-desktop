//! Main-window adapter for the built-in Slack connector.

#[cfg(windows)]
use serde::Serialize;
#[cfg(windows)]
use tauri::{AppHandle, State, WebviewWindow};

#[cfg(windows)]
use crate::slack_api::{bundled_origin, Channel, Message};
#[cfg(windows)]
use crate::slack_intent::Intent;
#[cfg(windows)]
use crate::slack_journal::Pending;
#[cfg(windows)]
use crate::{trusted, Host};

#[cfg(windows)]
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Connection {
    session_id: String,
    workspace_id: String,
    bot_id: String,
    channel: Channel,
    can_post: bool,
}

#[cfg(windows)]
#[derive(Serialize)]
#[serde(
    tag = "result",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Reply {
    Status {
        connection: Option<Connection>,
        journal_available: bool,
        pending: Option<Pending>,
    },
    Messages {
        session_id: String,
        messages: Vec<Message>,
    },
    Posted {
        session_id: String,
        ts: String,
    },
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn slack_connector(
    window: WebviewWindow,
    app: AppHandle,
    host: State<'_, Host>,
    input: Intent,
) -> Result<Reply, String> {
    require_window(&window)?;
    if !crate::addon_profiles::LIVE_CONNECTORS || std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
        return Err("connector_preview_disabled".into());
    }
    windows::command(&window, &app, &host, input).await
}

#[cfg(windows)]
fn require_window(window: &WebviewWindow) -> Result<(), String> {
    trusted(window)?;
    window
        .url()
        .ok()
        .filter(bundled_origin)
        .map(|_| ())
        .ok_or_else(|| "caller_denied".to_owned())
}

#[cfg(not(windows))]
#[tauri::command]
pub(crate) fn slack_connector() -> Result<(), String> {
    Err("slack_unsupported".to_owned())
}

#[cfg(windows)]
pub(crate) use windows::Session;

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::native_operation_lease::NativeOperationLease;
    use crate::native_review::{self, NativeApproval, ReviewDocument};
    use crate::private_store::new_id;
    use crate::slack_api::{
        valid_id, ApiError, BotToken, PostBody, Scopes, SlackApi, HISTORY_LIMIT, HISTORY_URL,
        POST_URL,
    };
    use crate::slack_journal::{DispatchError, SlackJournal};
    use crate::{now, operation, owner};
    use serde_json::json;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use tauri::Manager;

    pub(crate) struct Session {
        api: SlackApi,
        token: BotToken,
        scope: Scopes,
        connection: Connection,
    }

    impl Session {
        async fn verify_channel(&self) -> Result<(), String> {
            let channel = self
                .api
                .channel(
                    &self.token,
                    self.scope,
                    &self.connection.workspace_id,
                    &self.connection.channel.id,
                )
                .await
                .map_err(api_error)?;
            if channel != self.connection.channel {
                return Err("slack_channel_changed".to_owned());
            }
            Ok(())
        }
    }

    fn api_error(error: ApiError) -> String {
        error.code().to_owned()
    }

    fn require_network(window: &WebviewWindow, host: &Host) -> Result<(), String> {
        require_window(window)?;
        host.idle()?;
        if std::env::var_os("ASTER_DISABLE_LIVE").is_some() {
            return Err("slack_offline".to_owned());
        }
        host.release_lifecycle.require_current(now()?)?;
        Ok(())
    }

    fn local_base(app: &AppHandle) -> Result<PathBuf, String> {
        app.path()
            .local_data_dir()
            .map_err(|_| "slack_journal".to_owned())
    }

    fn status(app: &AppHandle, session: Option<&Session>) -> Reply {
        let journal = local_base(app)
            .and_then(|base| SlackJournal::open(&base).map_err(|_| "slack_journal".to_owned()));
        Reply::Status {
            connection: session.map(|active| active.connection.clone()),
            journal_available: journal.is_ok(),
            pending: journal.ok().and_then(|journal| journal.pending().cloned()),
        }
    }

    async fn native_approve(
        window: &WebviewWindow,
        guard: &NativeOperationLease,
        document: ReviewDocument,
    ) -> Result<(NativeApproval, ReviewDocument), String> {
        let hwnd = owner(window)?;
        let worker_lease = guard.worker_lease();
        tauri::async_runtime::spawn_blocking(move || {
            let _worker_lease = worker_lease;
            let approval = native_review::confirm_owned(&document, hwnd)
                .map_err(review_error)?
                .ok_or_else(|| "cancelled".to_owned())?;
            Ok((approval, document))
        })
        .await
        .map_err(|_| "native_review_unavailable".to_owned())?
    }

    fn review_error(error: native_review::ReviewError) -> String {
        match error {
            native_review::ReviewError::Cancelled => "cancelled",
            native_review::ReviewError::Expired => "native_review_expired",
            _ => "native_review_unavailable",
        }
        .to_owned()
    }

    async fn connect(
        window: &WebviewWindow,
        host: &Host,
        guard: &NativeOperationLease,
        workspace_id: String,
        channel_id: String,
    ) -> Result<Session, String> {
        if !valid_id(&workspace_id, b'T') || !valid_id(&channel_id, b'C') {
            return Err("slack_invalid_input".to_owned());
        }
        require_network(window, host)?;
        let hwnd = owner(window)?;
        let team = workspace_id.clone();
        let channel = channel_id.clone();
        let worker_lease = guard.worker_lease();
        let token = tauri::async_runtime::spawn_blocking(move || {
            let _worker_lease = worker_lease;
            crate::credential::prompt_slack_bot(hwnd, &team, &channel)
        })
        .await
        .map_err(|_| "slack_credentials".to_owned())?
        .map_err(|error| match error {
            crate::credential::CredentialError::Cancelled => "cancelled".to_owned(),
            _ => "slack_credentials".to_owned(),
        })?;
        require_network(window, host)?;
        let token = BotToken::new(token).map_err(api_error)?;
        let api = SlackApi::new().map_err(api_error)?;
        let (bot_id, scope) = api
            .authorise(&token, &workspace_id)
            .await
            .map_err(api_error)?;
        require_network(window, host)?;
        let channel = api
            .channel(&token, scope, &workspace_id, &channel_id)
            .await
            .map_err(api_error)?;
        Ok(Session {
            api,
            token,
            scope,
            connection: Connection {
                session_id: new_id().map_err(|_| "slack_unavailable")?,
                workspace_id,
                bot_id,
                channel,
                can_post: scope.can_post,
            },
        })
    }

    async fn read(
        window: &WebviewWindow,
        host: &Host,
        guard: &NativeOperationLease,
        active: &Session,
    ) -> Result<Reply, String> {
        let connection = &active.connection;
        let document = operation(json!({
            "operation": "Read recent messages in Slack",
            "destination": HISTORY_URL,
            "workspaceId": connection.workspace_id,
            "botId": connection.bot_id,
            "channel": connection.channel,
            "sessionId": connection.session_id,
            "messageLimit": HISTORY_LIMIT,
            "effect": "Display up to ten recent text messages in the Slack plugin."
        }))?;
        let (approval, document) = native_approve(window, guard, document).await?;
        require_network(window, host)?;
        active.verify_channel().await?;
        require_network(window, host)?;
        approval
            .consume(document.binding_sha256())
            .map_err(review_error)?;
        let messages = active
            .api
            .history(&active.token, active.scope, &connection.channel.id)
            .await
            .map_err(api_error)?;
        Ok(Reply::Messages {
            session_id: connection.session_id.clone(),
            messages,
        })
    }

    async fn post(
        window: &WebviewWindow,
        app: &AppHandle,
        host: &Host,
        guard: &NativeOperationLease,
        active: &Session,
        text: String,
    ) -> Result<Reply, String> {
        if !active.scope.can_post {
            return Err("slack_permissions".to_owned());
        }
        if active.token.appears_in(&text) {
            return Err("slack_invalid_input".to_owned());
        }
        let connection = &active.connection;
        let body = PostBody::new(&connection.channel.id, &text).map_err(api_error)?;
        let mut journal = SlackJournal::open(&local_base(app)?).map_err(|_| "slack_journal")?;
        if journal.pending().is_some() {
            return Err("slack_delivery_pending".to_owned());
        }
        let pending = Pending {
            operation_id: new_id().map_err(|_| "slack_journal")?,
            workspace_id: connection.workspace_id.clone(),
            channel_id: connection.channel.id.clone(),
        };
        let deadline = Instant::now() + Duration::from_secs(90);
        let document = operation(json!({
            "operation": "Post one message to Slack as the connected bot",
            "destination": POST_URL,
            "pending": pending,
            "channelName": connection.channel.name,
            "botId": connection.bot_id,
            "sessionId": connection.session_id,
            "message": text,
            "exactOutboundUtf8": body.payload(),
            "effect": "Publish this message so members of the selected channel can see it."
        }))?
        .with_source_deadline(deadline);
        let (approval, document) = native_approve(window, guard, document).await?;
        require_network(window, host)?;
        active.verify_channel().await?;
        require_network(window, host)?;
        approval
            .consume(document.binding_sha256())
            .map_err(review_error)?;
        let ts = journal
            .dispatch(pending, || async {
                require_network(window, host)?;
                if Instant::now() >= deadline {
                    return Err("native_review_expired".to_owned());
                }
                active
                    .api
                    .post(&active.token, active.scope, &body)
                    .await
                    .map_err(api_error)
            })
            .await
            .map_err(|error| match error {
                DispatchError::Journal => "slack_journal",
                DispatchError::Unknown => "slack_delivery_unknown",
                DispatchError::Receipt => "slack_receipt_unavailable",
            })?;
        Ok(Reply::Posted {
            session_id: connection.session_id.clone(),
            ts,
        })
    }

    async fn acknowledge(
        window: &WebviewWindow,
        app: &AppHandle,
        host: &Host,
        guard: &NativeOperationLease,
        operation_id: String,
    ) -> Result<(), String> {
        let mut journal = SlackJournal::open(&local_base(app)?).map_err(|_| "slack_journal")?;
        let pending = journal
            .pending()
            .filter(|pending| pending.operation_id == operation_id)
            .ok_or_else(|| "slack_delivery_changed".to_owned())?;
        let document = operation(json!({
            "operation": "Acknowledge the pending Slack post after checking Slack",
            "pending": pending,
            "operatorAttestation": "I checked the original workspace and channel in Slack. I understand that this clears Aster’s local block and will not post or retry a message."
        }))?;
        let (approval, document) = native_approve(window, guard, document).await?;
        require_window(window)?;
        host.idle()?;
        approval
            .consume(document.binding_sha256())
            .map_err(review_error)?;
        journal
            .checked(operation_id)
            .map_err(|_| "slack_journal".to_owned())
    }

    fn selected<'a>(session: Option<&'a Session>, id: &str) -> Result<&'a Session, String> {
        session
            .filter(|active| active.connection.session_id == id)
            .ok_or_else(|| "slack_session_changed".to_owned())
    }

    pub(super) async fn command(
        window: &WebviewWindow,
        app: &AppHandle,
        host: &Host,
        input: Intent,
    ) -> Result<Reply, String> {
        let mut session = host.slack_session.try_lock().map_err(|_| "slack_busy")?;
        match input {
            Intent::Status {} => return Ok(status(app, session.as_ref())),
            Intent::Disconnect { session_id } => {
                selected(session.as_ref(), &session_id)?;
                *session = None;
                return Ok(status(app, None));
            }
            _ => {}
        }
        let guard = host.enter_native_dialog()?;
        host.idle()?;
        let result = match input {
            Intent::Connect {
                workspace_id,
                channel_id,
            } => {
                if session.is_some() {
                    return Err("slack_session_changed".to_owned());
                }
                *session = Some(connect(window, host, &guard, workspace_id, channel_id).await?);
                Ok(status(app, session.as_ref()))
            }
            Intent::Read { session_id } => {
                require_network(window, host)?;
                read(
                    window,
                    host,
                    &guard,
                    selected(session.as_ref(), &session_id)?,
                )
                .await
            }
            Intent::Send { session_id, text } => {
                require_network(window, host)?;
                post(
                    window,
                    app,
                    host,
                    &guard,
                    selected(session.as_ref(), &session_id)?,
                    text,
                )
                .await
            }
            Intent::Acknowledge { operation_id } => {
                acknowledge(window, app, host, &guard, operation_id).await?;
                Ok(status(app, session.as_ref()))
            }
            _ => unreachable!("local status and disconnect handled above"),
        };
        if result.as_ref().err().is_some_and(|code| {
            matches!(code.as_str(), "slack_credentials" | "slack_channel_changed")
        }) {
            *session = None;
        }
        result
    }
}
