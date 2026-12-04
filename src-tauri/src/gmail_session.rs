//! Process-local Gmail grants and result handles.
use crate::gmail_api::{Message, Page, Result, Summary, Token};
use serde::{Deserialize, Serialize};
use std::{
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Intent {
    Connect {},
    Inbox {},
    Search { query: String },
    Read { list_id: String, index: usize },
    Disconnect {},
}

#[derive(Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Status {
    Disconnected,
    AwaitingBrowser { expires_in: u64 },
    Connected { expires_in: u64 },
    SignInFailed { reason: &'static str },
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Reply {
    Status {
        status: Status,
    },
    Messages {
        list_id: String,
        messages: Vec<Summary>,
        more_available: bool,
    },
    Message {
        message: Message,
    },
}

enum Phase {
    Disconnected,
    AwaitingBrowser(Instant),
    Connected(Instant, Arc<Token>),
    SignInFailed(&'static str),
}

pub(crate) type Cancellation = watch::Receiver<bool>;

struct Selection {
    handle: String,
    ids: Vec<String>,
}

pub(crate) struct Session {
    phase: Phase,
    cancellation: watch::Sender<bool>,
    selection: Option<Selection>,
    sequence: u64,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            phase: Phase::Disconnected,
            cancellation: watch::channel(false).0,
            selection: None,
            sequence: 0,
        }
    }
}

fn remaining(expires: Instant, now: Instant) -> u64 {
    let duration = expires.saturating_duration_since(now);
    duration.as_secs() + u64::from(duration.subsec_nanos() != 0)
}

impl Session {
    pub(crate) fn disconnect(&mut self) {
        self.phase = Phase::Disconnected;
        self.selection = None;
        self.cancellation.send_replace(true);
        self.cancellation = watch::channel(false).0;
    }

    pub(crate) fn prune(&mut self, now: Instant) {
        match self.phase {
            Phase::Connected(expires, _) if expires <= now => self.disconnect(),
            Phase::AwaitingBrowser(expires) if expires <= now => {
                self.disconnect();
                self.phase = Phase::SignInFailed("gmail_sign_in_expired");
            }
            _ => {}
        }
    }

    pub(crate) fn status(&mut self, now: Instant) -> Status {
        self.prune(now);
        match self.phase {
            Phase::Disconnected => Status::Disconnected,
            Phase::SignInFailed(reason) => Status::SignInFailed { reason },
            Phase::AwaitingBrowser(expires) => Status::AwaitingBrowser {
                expires_in: remaining(expires, now),
            },
            Phase::Connected(expires, _) => Status::Connected {
                expires_in: remaining(expires, now),
            },
        }
    }

    pub(crate) fn begin(&mut self, now: Instant) -> Result<Cancellation> {
        self.prune(now);
        match self.phase {
            Phase::Disconnected | Phase::SignInFailed(_) => Ok(self.cancellation.subscribe()),
            _ => Err("gmail_already_active"),
        }
    }

    pub(crate) fn current(&mut self, cancellation: &Cancellation, now: Instant) -> Result<()> {
        self.prune(now);
        if *cancellation.borrow() {
            return Err("gmail_cancelled");
        }
        Ok(())
    }

    pub(crate) fn wait_for_browser(
        &mut self,
        cancellation: &Cancellation,
        expires: Instant,
        now: Instant,
    ) -> Result<Status> {
        self.current(cancellation, now)?;
        if !matches!(self.phase, Phase::Disconnected | Phase::SignInFailed(_)) {
            return Err("gmail_already_active");
        }
        if expires <= now {
            return Err("gmail_sign_in_expired");
        }
        self.phase = Phase::AwaitingBrowser(expires);
        Ok(self.status(now))
    }

    pub(crate) fn finish_sign_in(
        &mut self,
        cancellation: &Cancellation,
        outcome: Result<Token>,
        started: Instant,
        now: Instant,
    ) -> Result<()> {
        self.current(cancellation, now)?;
        if !matches!(self.phase, Phase::AwaitingBrowser(_)) {
            return Err("gmail_cancelled");
        }
        match outcome {
            Ok(token) => {
                let expires = started + Duration::from_secs(token.expires_in);
                if expires <= now {
                    self.disconnect();
                    self.phase = Phase::SignInFailed("gmail_sign_in_expired");
                } else {
                    self.phase = Phase::Connected(expires, Arc::new(token));
                }
            }
            Err(reason) => {
                self.disconnect();
                self.phase = Phase::SignInFailed(reason);
            }
        }
        Ok(())
    }

    pub(crate) fn access(&mut self, now: Instant) -> Result<(Cancellation, Arc<Token>)> {
        self.prune(now);
        match &self.phase {
            Phase::Connected(_, token) => Ok((self.cancellation.subscribe(), Arc::clone(token))),
            _ => Err("gmail_not_connected"),
        }
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub(crate) fn select(&self, list_id: &str, index: usize) -> Result<String> {
        self.selection
            .as_ref()
            .filter(|list| list.handle == list_id)
            .and_then(|list| list.ids.get(index))
            .cloned()
            .ok_or("gmail_selection_expired")
    }

    pub(crate) fn publish(&mut self, page: Page) -> Result<Reply> {
        self.sequence = self.sequence.checked_add(1).ok_or("gmail_unavailable")?;
        let list_id = self.sequence.to_string();
        let (ids, messages) = page.entries.into_iter().unzip();
        self.selection = Some(Selection {
            handle: list_id.clone(),
            ids,
        });
        Ok(Reply::Messages {
            list_id,
            messages,
            more_available: page.more_available,
        })
    }

    pub(crate) fn finish_read<T>(
        &mut self,
        cancellation: &Cancellation,
        result: Result<T>,
        now: Instant,
    ) -> Result<T> {
        self.current(cancellation, now)?;
        if matches!(result, Err("gmail_reconnect_required")) {
            self.disconnect();
        }
        result
    }
}

pub(crate) async fn cancellable<T>(
    cancellation: &Cancellation,
    work: impl Future<Output = Result<T>>,
) -> Result<T> {
    if *cancellation.borrow() {
        return Err("gmail_cancelled");
    }
    let mut cancellation = cancellation.clone();
    tokio::select! {
        biased;
        _ = cancellation.changed() => Err("gmail_cancelled"),
        result = work => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gmail_api::tests::token_fixture;
    use serde_json::json;

    fn start(session: &mut Session, now: Instant) -> Cancellation {
        let cancellation = session.begin(now).unwrap();
        let expires = now + Duration::from_secs(180);
        let status = session
            .wait_for_browser(&cancellation, expires, now)
            .unwrap();
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({"state":"awaitingBrowser", "expiresIn":180})
        );
        cancellation
    }

    fn connect(session: &mut Session, now: Instant) -> Cancellation {
        let cancellation = start(session, now);
        session
            .finish_sign_in(&cancellation, Ok(token_fixture()), now, now)
            .unwrap();
        assert_eq!(
            serde_json::to_value(session.status(now)).unwrap(),
            json!({"state":"connected", "expiresIn":3600})
        );
        cancellation
    }

    #[test]
    fn gmail_ipc_denies_unknown_ops_extra_fields_and_renderer_credentials() {
        for kind in ["connect", "inbox", "disconnect"] {
            assert!(serde_json::from_value::<Intent>(json!({"kind":kind})).is_ok());
            assert!(
                serde_json::from_value::<Intent>(json!({"kind":kind, "token":"synthetic"}))
                    .is_err()
            );
        }
        for intent in [
            json!({"kind":"send"}),
            json!({"kind":"read","listId":"1","index":0,"id":"a1"}),
            json!({"kind":"search","query":"test","account":"other@example.test"}),
            json!({"kind":"search","query":"test","endpoint":"https://example.test"}),
        ] {
            assert!(serde_json::from_value::<Intent>(intent).is_err());
        }
        assert!(matches!(
            serde_json::from_value::<Intent>(json!({"kind":"read","listId":"1","index":0}))
                .unwrap(),
            Intent::Read { index: 0, .. }
        ));
    }

    #[test]
    fn gmail_session_parts_expire_and_ignore_a_late_token_after_disconnect() {
        let now = Instant::now();
        let mut state = Session::default();
        assert_eq!(
            serde_json::to_value(state.status(now)).unwrap(),
            json!({"state":"disconnected"})
        );
        assert!(state.access(now).is_err());
        let previous = start(&mut state, now);
        assert!(state.begin(now).is_err());
        state.disconnect();
        assert_eq!(
            state.finish_sign_in(&previous, Ok(token_fixture()), now, now),
            Err("gmail_cancelled")
        );
        let current = start(&mut state, now);
        assert!(state
            .finish_sign_in(
                &current,
                Ok(token_fixture()),
                now,
                now + Duration::from_secs(180)
            )
            .is_err());
        assert!(matches!(
            state.status(now),
            Status::SignInFailed {
                reason: "gmail_sign_in_expired"
            }
        ));
    }

    #[test]
    fn gmail_disclosure_receipts_are_local_and_invalidated_on_reconnect_or_relist() {
        let now = Instant::now();
        let mut state = Session::default();
        let first = connect(&mut state, now);
        let page = |id: &str| Page {
            entries: vec![(
                id.into(),
                Summary {
                    subject: "Synthetic mail".into(),
                    sender: "".into(),
                    received_at: "".into(),
                    preview: "".into(),
                },
            )],
            more_available: true,
        };
        let reply = state.publish(page("first-provider-id")).unwrap();
        assert_eq!(
            serde_json::to_value(reply).unwrap(),
            json!({
                "kind":"messages","listId":"1","moreAvailable":true,
                "messages":[{"subject":"Synthetic mail","sender":"","receivedAt":"","preview":""}]
            })
        );
        assert_eq!(state.select("1", 0).unwrap(), "first-provider-id");
        assert!(state.select("1", 1).is_err());
        assert!(state.select("first-provider-id", 0).is_err());
        let _ = state.publish(page("second-provider-id")).unwrap();
        assert!(state.select("1", 0).is_err());
        assert_eq!(state.select("2", 0).unwrap(), "second-provider-id");
        assert_eq!(
            state.finish_read::<()>(&first, Err("gmail_reconnect_required"), now),
            Err("gmail_reconnect_required")
        );
        assert!(state.select("2", 0).is_err());
        assert_eq!(
            state.finish_read(&first, Ok(()), now),
            Err("gmail_cancelled")
        );
        let next = connect(&mut state, now);
        assert_eq!(
            state.finish_read(&next, Ok(()), now + Duration::from_secs(3600)),
            Err("gmail_cancelled")
        );
    }

    #[tokio::test]
    async fn gmail_disconnection_prevents_dispatch_and_cancels_pending_work() {
        let (sender, receiver) = watch::channel(false);
        let (outcome, _) = tokio::join!(
            cancellable(&receiver, std::future::pending::<Result<()>>()),
            async {
                sender.send_replace(true);
            }
        );
        assert_eq!(outcome, Err("gmail_cancelled"));
        let result = cancellable(&receiver, async {
            panic!("cancelled future was polled");
            #[allow(unreachable_code)]
            Ok(())
        })
        .await;
        assert_eq!(result, Err("gmail_cancelled"));
    }
}
