//! Monotonic grants and renderer result handles. All network I/O happens outside the lock.
use crate::outlook_email::{Device, Page, Poll, Reply, Result, Status, Token};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;

pub(crate) type Cancellation = watch::Receiver<bool>;

struct Pending {
    client_id: String,
    device: Arc<Device>,
    expires: Instant,
    interval: Duration,
    next_check: Instant,
}

enum Phase {
    Disconnected,
    Pending(Pending),
    Connected { token: Arc<Token>, expires: Instant },
}

struct Selection {
    list_id: String,
    ids: Vec<String>,
}

pub(crate) struct SignInCheck {
    pub(crate) client_id: String,
    pub(crate) device: Arc<Device>,
    pub(crate) cancellation: Cancellation,
}

pub(crate) struct MailAccess {
    pub(crate) token: Arc<Token>,
    pub(crate) cancellation: Cancellation,
}

pub(crate) struct Session {
    phase: Phase,
    cancellation: watch::Sender<bool>,
    selection: Option<Selection>,
    list_counter: u64,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            phase: Phase::Disconnected,
            cancellation: watch::channel(false).0,
            selection: None,
            list_counter: 0,
        }
    }
}

fn remaining(deadline: Instant, now: Instant) -> u64 {
    let duration = deadline.saturating_duration_since(now);
    duration.as_secs() + u64::from(duration.subsec_nanos() != 0)
}

impl Session {
    pub(crate) fn disconnect(&mut self) {
        self.phase = Phase::Disconnected;
        self.cancellation.send_replace(true);
        self.cancellation = watch::channel(false).0;
        self.selection = None;
    }

    pub(crate) fn prune(&mut self, now: Instant) {
        let expired = match &self.phase {
            Phase::Disconnected => false,
            Phase::Pending(pending) => now >= pending.expires,
            Phase::Connected { expires, .. } => now >= *expires,
        };
        if expired {
            self.disconnect();
        }
    }

    pub(crate) fn status(&mut self, now: Instant) -> Status {
        self.prune(now);
        match &self.phase {
            Phase::Disconnected => Status::Disconnected,
            Phase::Pending(pending) => Status::AwaitingSignIn {
                user_code: pending.device.user_code.clone(),
                verification_uri: pending.device.verification_uri.clone(),
                expires_in: remaining(pending.expires, now),
                check_in: remaining(pending.next_check, now),
            },
            Phase::Connected { expires, .. } => Status::Connected {
                expires_in: remaining(*expires, now),
            },
        }
    }

    pub(crate) fn begin(&mut self, now: Instant) -> Result<Cancellation> {
        self.prune(now);
        if !matches!(self.phase, Phase::Disconnected) {
            return Err("outlook_already_active");
        }
        Ok(self.cancellation.subscribe())
    }

    pub(crate) fn current(&mut self, cancellation: &Cancellation, now: Instant) -> Result<()> {
        self.prune(now);
        if *cancellation.borrow() {
            return Err("outlook_cancelled");
        }
        Ok(())
    }

    pub(crate) fn accept_device(
        &mut self,
        cancellation: &Cancellation,
        client_id: String,
        device: Device,
        started: Instant,
        now: Instant,
    ) -> Result<Status> {
        self.current(cancellation, now)?;
        if !matches!(self.phase, Phase::Disconnected) {
            return Err("outlook_already_active");
        }
        let expires = started + Duration::from_secs(device.expires_in);
        if now >= expires {
            return Err("outlook_sign_in_expired");
        }
        let interval = Duration::from_secs(device.interval);
        self.phase = Phase::Pending(Pending {
            client_id,
            device: Arc::new(device),
            expires,
            interval,
            next_check: now + interval,
        });
        Ok(self.status(now))
    }

    pub(crate) fn check_sign_in(&mut self, now: Instant) -> Result<SignInCheck> {
        self.prune(now);
        let Phase::Pending(pending) = &mut self.phase else {
            return Err("outlook_sign_in_unavailable");
        };
        if now < pending.next_check {
            return Err("outlook_check_too_soon");
        }
        pending.next_check = now + pending.interval;
        Ok(SignInCheck {
            client_id: pending.client_id.clone(),
            device: Arc::clone(&pending.device),
            cancellation: self.cancellation.subscribe(),
        })
    }

    pub(crate) fn accept_sign_in(
        &mut self,
        cancellation: &Cancellation,
        outcome: Result<Poll>,
        started: Instant,
        now: Instant,
    ) -> Result<Status> {
        self.current(cancellation, now)?;
        match outcome {
            Ok(Poll::Pending) => {}
            Ok(Poll::SlowDown) => {
                let Phase::Pending(pending) = &mut self.phase else {
                    return Err("outlook_sign_in_unavailable");
                };
                pending.interval += Duration::from_secs(5);
                pending.next_check = now + pending.interval;
            }
            Ok(Poll::Granted(token)) => {
                let expires = started + Duration::from_secs(token.expires_in);
                if now >= expires || !matches!(self.phase, Phase::Pending(_)) {
                    self.disconnect();
                    return Err("outlook_sign_in_expired");
                }
                self.phase = Phase::Connected {
                    token: Arc::new(token),
                    expires,
                };
            }
            Ok(Poll::Declined) => {
                self.disconnect();
                return Err("outlook_sign_in_declined");
            }
            Ok(Poll::Expired) => {
                self.disconnect();
                return Err("outlook_sign_in_expired");
            }
            Err(error) => {
                if !matches!(
                    error,
                    "outlook_service_unavailable" | "outlook_rate_limited"
                ) {
                    self.disconnect();
                }
                return Err(error);
            }
        }
        Ok(self.status(now))
    }

    pub(crate) fn mail_access(&mut self, now: Instant) -> Result<MailAccess> {
        self.prune(now);
        let Phase::Connected { token, .. } = &self.phase else {
            return Err("outlook_not_connected");
        };
        Ok(MailAccess {
            token: Arc::clone(token),
            cancellation: self.cancellation.subscribe(),
        })
    }

    pub(crate) fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub(crate) fn select_message(&self, list_id: &str, index: usize) -> Result<String> {
        self.selection
            .as_ref()
            .filter(|selection| selection.list_id == list_id)
            .and_then(|selection| selection.ids.get(index))
            .cloned()
            .ok_or("outlook_selection_expired")
    }

    pub(crate) fn publish(&mut self, page: Page) -> Result<Reply> {
        self.list_counter = self
            .list_counter
            .checked_add(1)
            .ok_or("outlook_unavailable")?;
        let list_id = self.list_counter.to_string();
        let (ids, messages) = page.entries.into_iter().unzip();
        self.selection = Some(Selection {
            list_id: list_id.clone(),
            ids,
        });
        Ok(Reply::Messages {
            list_id,
            messages,
            more_available: page.more_available,
        })
    }

    pub(crate) fn finish_mail<T>(
        &mut self,
        cancellation: &Cancellation,
        result: Result<T>,
        now: Instant,
    ) -> Result<T> {
        self.current(cancellation, now)?;
        if matches!(result, Err("outlook_reconnect_required")) {
            self.disconnect();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outlook_email::fixtures::{device_fixture, granted_fixture, CLIENT_ID};
    use crate::outlook_email::Summary;
    use serde_json::json;

    fn start(session: &mut Session, now: Instant) -> Cancellation {
        let cancellation = session.begin(now).unwrap();
        let state = session
            .accept_device(&cancellation, CLIENT_ID.into(), device_fixture(), now, now)
            .unwrap();
        assert!(matches!(state, Status::AwaitingSignIn { check_in: 5, .. }));
        cancellation
    }

    fn connected(session: &mut Session, start_at: Instant) -> Instant {
        start(session, start_at);
        let now = start_at + Duration::from_secs(5);
        let attempt = session.check_sign_in(now).unwrap();
        assert!(matches!(
            session
                .accept_sign_in(&attempt.cancellation, Ok(granted_fixture()), now, now)
                .unwrap(),
            Status::Connected { expires_in: 3600 }
        ));
        now
    }

    fn page(id: &str) -> Page {
        Page {
            entries: vec![(
                id.into(),
                Summary {
                    subject: "Synthetic".into(),
                    sender: String::new(),
                    received_at: String::new(),
                    preview: String::new(),
                },
            )],
            more_available: false,
        }
    }

    #[test]
    fn outlook_status_never_serialises_authentication_secrets() {
        let mut session = Session::default();
        let now = Instant::now();
        assert_eq!(
            serde_json::to_value(session.status(now)).unwrap(),
            json!({"state": "disconnected"})
        );
        let cancellation = start(&mut session, now);
        assert_eq!(
            serde_json::to_value(session.status(now)).unwrap(),
            json!({
                "state": "awaitingSignIn", "userCode": "QA67-ASTER", "verificationUri": "https://microsoft.com/devicelogin",
                "expiresIn": 900, "checkIn": 5
            })
        );
        let now = now + Duration::from_secs(5);
        let attempt = session.check_sign_in(now).unwrap();
        assert_eq!(attempt.client_id, CLIENT_ID);
        let _ = &attempt.device;
        let status = session
            .accept_sign_in(&cancellation, Ok(granted_fixture()), now, now)
            .unwrap();
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({"state": "connected", "expiresIn": 3600})
        );
        let access = session.mail_access(now).unwrap();
        assert_eq!(access.token.access_token.as_str(), "fixture-access-token");
    }

    #[test]
    fn outlook_manual_poll_honours_interval_pending_backoff_and_deadline() {
        let mut session = Session::default();
        let now = Instant::now();
        let cancellation = start(&mut session, now);
        let after = |seconds| now + Duration::from_secs(seconds);
        assert!(matches!(
            session.check_sign_in(after(4)),
            Err("outlook_check_too_soon")
        ));
        assert!(session.check_sign_in(after(5)).is_ok());
        assert!(matches!(
            session
                .accept_sign_in(&cancellation, Ok(Poll::Pending), after(5), after(7))
                .unwrap(),
            Status::AwaitingSignIn { check_in: 3, .. }
        ));
        assert!(session.check_sign_in(after(10)).is_ok());
        assert!(matches!(
            session
                .accept_sign_in(&cancellation, Ok(Poll::SlowDown), after(10), after(11))
                .unwrap(),
            Status::AwaitingSignIn { check_in: 10, .. }
        ));
        assert!(matches!(
            session.check_sign_in(after(20)),
            Err("outlook_check_too_soon")
        ));
        assert!(session.check_sign_in(after(21)).is_ok());
        assert!(matches!(
            session.check_sign_in(after(900)),
            Err("outlook_sign_in_unavailable")
        ));
        assert!(*cancellation.borrow());
    }

    #[test]
    fn outlook_sign_in_denial_revokes_session_and_requires_new_code() {
        let mut session = Session::default();
        let now = Instant::now();
        let cancellation = start(&mut session, now);
        let checked = now + Duration::from_secs(5);
        assert!(session.check_sign_in(checked).is_ok());
        assert!(matches!(
            session.accept_sign_in(&cancellation, Ok(Poll::Declined), checked, checked),
            Err("outlook_sign_in_declined")
        ));
        assert!(*cancellation.borrow());
        assert!(matches!(session.status(checked), Status::Disconnected));
        assert!(matches!(
            session.mail_access(checked),
            Err("outlook_not_connected")
        ));
    }

    #[test]
    fn outlook_disconnect_invalidates_begin_poll_and_selection_receipts() {
        let mut session = Session::default();
        let now = Instant::now();
        let old = session.begin(now).unwrap();
        session.disconnect();
        assert!(matches!(
            session.accept_device(&old, CLIENT_ID.into(), device_fixture(), now, now),
            Err("outlook_cancelled")
        ));
        let old = start(&mut session, now);
        let now = now + Duration::from_secs(5);
        assert!(session.check_sign_in(now).is_ok());
        session.disconnect();
        assert!(matches!(
            session.accept_sign_in(&old, Ok(granted_fixture()), now, now),
            Err("outlook_cancelled")
        ));
        assert!(matches!(
            session.mail_access(now),
            Err("outlook_not_connected")
        ));
        let now = connected(&mut session, now);
        let request = session.mail_access(now).unwrap();
        session.disconnect();
        assert!(matches!(
            session.finish_mail(&request.cancellation, Ok(page("AQAX")), now),
            Err("outlook_cancelled")
        ));
        assert!(matches!(session.status(now), Status::Disconnected));
    }

    #[test]
    fn outlook_result_handle_excludes_arbitrary_and_previous_ids() {
        let mut session = Session::default();
        let _now = connected(&mut session, Instant::now());
        let Reply::Messages { list_id, .. } = session.publish(page("AQAX")).unwrap() else {
            panic!();
        };
        assert_eq!(session.select_message(&list_id, 0).unwrap(), "AQAX");
        assert!(session.select_message(&list_id, 1).is_err());
        assert!(session.select_message("AQAX", 0).is_err());
        let next = session.publish(page("AQAY")).unwrap();
        let payload = serde_json::to_value(next).unwrap();
        assert_eq!(
            payload,
            json!({
                "kind":"messages", "listId":"2", "moreAvailable":false,
                "messages":[{"subject":"Synthetic","sender":"","receivedAt":"","preview":""}]
            })
        );
        assert!(session.select_message(&list_id, 0).is_err());
        session.clear_selection();
        assert!(session.select_message("2", 0).is_err());
    }

    #[test]
    fn outlook_expiry_and_provider_revocation_close_access_and_erase_selection() {
        let mut session = Session::default();
        let now = connected(&mut session, Instant::now());
        let request = session.mail_access(now).unwrap();
        let _ = session.publish(page("AQAX")).unwrap();
        assert_eq!(
            session.finish_mail::<()>(
                &request.cancellation,
                Err("outlook_reconnect_required"),
                now
            ),
            Err("outlook_reconnect_required")
        );
        assert!(session.select_message("1", 0).is_err());
        assert!(*request.cancellation.borrow());
        let now = connected(&mut session, now);
        let request = session.mail_access(now).unwrap();
        assert!(matches!(
            session.finish_mail(
                &request.cancellation,
                Ok(()),
                now + Duration::from_secs(3600)
            ),
            Err("outlook_cancelled")
        ));
        assert!(matches!(
            session.status(now + Duration::from_secs(3600)),
            Status::Disconnected
        ));
    }
}
