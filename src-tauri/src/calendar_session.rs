//! Calendar tokens and cancellation remain in memory, separate from Gmail and Drive.
use crate::{
    calendar_contract::{Agenda, Busy, Mode, Result},
    google_oauth::{Cancellation, Token},
};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Intent {
    Connect { mode: Mode },
    Query { from: String, to: String },
    Disconnect {},
}
#[derive(Debug, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum Status {
    Unavailable,
    Disconnected,
    Connecting { mode: Mode, expires_in: u64 },
    Connected { mode: Mode, expires_in: u64 },
}
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Reply {
    Status { status: Status },
    Agenda { agenda: Agenda },
    Availability { busy: Vec<Busy> },
}
enum Phase {
    Disconnected,
    Connecting {
        mode: Mode,
        deadline: Instant,
    },
    Connected {
        mode: Mode,
        deadline: Instant,
        token: Arc<Token>,
    },
}
pub(crate) struct Session {
    phase: Phase,
    cancellation: watch::Sender<bool>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            phase: Phase::Disconnected,
            cancellation: watch::channel(false).0,
        }
    }
}
fn remaining(deadline: Instant, now: Instant) -> u64 {
    let d = deadline.saturating_duration_since(now);
    d.as_secs() + u64::from(d.subsec_nanos() != 0)
}
impl Session {
    pub(crate) fn disconnect(&mut self) {
        self.cancellation.send_replace(true);
        self.phase = Phase::Disconnected;
        self.cancellation = watch::channel(false).0;
    }
    pub(crate) fn prune(&mut self, now: Instant) {
        let expired = match &self.phase {
            Phase::Disconnected => false,
            Phase::Connecting { deadline, .. } | Phase::Connected { deadline, .. } => {
                now >= *deadline
            }
        };
        if expired {
            self.disconnect();
        }
    }
    pub(crate) fn status(&mut self, now: Instant) -> Status {
        self.prune(now);
        match &self.phase {
            Phase::Disconnected => Status::Disconnected,
            Phase::Connecting { mode, deadline } => Status::Connecting {
                mode: *mode,
                expires_in: remaining(*deadline, now),
            },
            Phase::Connected { mode, deadline, .. } => Status::Connected {
                mode: *mode,
                expires_in: remaining(*deadline, now),
            },
        }
    }
    pub(crate) fn begin(&mut self, mode: Mode, now: Instant) -> Result<Cancellation> {
        self.prune(now);
        if !matches!(&self.phase, Phase::Disconnected) {
            return Err("calendar_already_active");
        }
        self.disconnect();
        self.phase = Phase::Connecting {
            mode,
            deadline: now + Duration::from_secs(300),
        };
        Ok(self.cancellation.subscribe())
    }
    fn current(&mut self, cancellation: &Cancellation, now: Instant) -> Result<()> {
        self.prune(now);
        // Every transition out of a session invalidates the previous receiver, even after reconnect.
        if *cancellation.borrow() || !self.cancellation.subscribe().same_channel(cancellation) {
            return Err("google_cancelled");
        }
        Ok(())
    }
    pub(crate) fn check_connect(
        &mut self,
        cancellation: &Cancellation,
        mode: Mode,
        now: Instant,
    ) -> Result<Instant> {
        self.current(cancellation, now)?;
        match &self.phase {
            Phase::Connecting {
                mode: active,
                deadline,
            } if *active == mode => Ok(*deadline),
            _ => Err("calendar_not_connected"),
        }
    }
    pub(crate) fn finish_connect(
        &mut self,
        cancellation: &Cancellation,
        mode: Mode,
        token: Token,
        started: Instant,
        now: Instant,
    ) -> Result<Status> {
        self.check_connect(cancellation, mode, now)?;
        let deadline = started + Duration::from_secs(token.expires_in.min(3600));
        if now >= deadline {
            self.disconnect();
            return Err("google_sign_in_expired");
        }
        self.phase = Phase::Connected {
            mode,
            deadline,
            token: Arc::new(token),
        };
        Ok(self.status(now))
    }
    pub(crate) fn abort_connect(&mut self, cancellation: &Cancellation, mode: Mode, now: Instant) {
        if self.check_connect(cancellation, mode, now).is_ok() {
            self.disconnect();
        }
    }
    pub(crate) fn access(&mut self, now: Instant) -> Result<(Mode, Cancellation)> {
        self.prune(now);
        match &self.phase {
            Phase::Connected { mode, .. } => Ok((*mode, self.cancellation.subscribe())),
            _ => Err("calendar_not_connected"),
        }
    }
    pub(crate) fn read_token(
        &mut self,
        cancellation: &Cancellation,
        mode: Mode,
        now: Instant,
    ) -> Result<(Arc<Token>, Instant)> {
        self.current(cancellation, now)?;
        match &self.phase {
            Phase::Connected {
                mode: active,
                deadline,
                token,
            } if *active == mode => Ok((Arc::clone(token), *deadline)),
            _ => Err("calendar_not_connected"),
        }
    }
    pub(crate) fn finish_read(
        &mut self,
        cancellation: &Cancellation,
        mode: Mode,
        now: Instant,
    ) -> Result<()> {
        self.read_token(cancellation, mode, now).map(|_| ())
    }
    pub(crate) fn reject_token(&mut self, cancellation: &Cancellation, mode: Mode, now: Instant) {
        if self.finish_read(cancellation, mode, now).is_ok() {
            self.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::google_oauth::parse_token;
    use serde_json::json;
    fn token(mode: Mode) -> Token {
        parse_token(json!({"access_token":"fixture-token","expires_in":60,"token_type":"Bearer","scope":mode.scope()}).to_string().as_bytes(),mode.scope()).unwrap()
    }
    #[test]
    fn closed_intents_reject_renderer_tokens_and_mutation() {
        for input in [
            r#"{"kind":"create","title":"x"}"#,
            r#"{"kind":"query","from":"2026-12-03","to":"2026-12-04","calendarId":"other"}"#,
            r#"{"kind":"connect","mode":"agenda","token":"x"}"#,
            r#"{"kind":"connect","mode":"write"}"#,
            r#"{"kind":"disconnect","approved":true}"#,
        ] {
            assert!(serde_json::from_str::<Intent>(input).is_err());
        }
        assert!(serde_json::from_str::<Intent>(r#"{"kind":"connect","mode":"agenda"}"#).is_ok());
    }
    #[test]
    fn cancellation_expiry_and_mode_are_host_bound() {
        let now = Instant::now();
        let mut s = Session::default();
        assert!(s.access(now).is_err());
        let old = s.begin(Mode::Agenda, now).unwrap();
        assert!(s.begin(Mode::Availability, now).is_err());
        s.disconnect();
        let fresh = s.begin(Mode::Availability, now).unwrap();
        assert!(*old.borrow());
        assert!(s
            .finish_connect(&old, Mode::Agenda, token(Mode::Agenda), now, now)
            .is_err());
        assert!(s
            .finish_connect(&fresh, Mode::Agenda, token(Mode::Agenda), now, now)
            .is_err());
        s.finish_connect(
            &fresh,
            Mode::Availability,
            token(Mode::Availability),
            now,
            now,
        )
        .unwrap();
        assert!(s.read_token(&fresh, Mode::Agenda, now).is_err());
        assert!(s.read_token(&fresh, Mode::Availability, now).is_ok());
        assert!(s
            .finish_read(&fresh, Mode::Availability, now + Duration::from_secs(60))
            .is_err());
        assert!(*fresh.borrow());
        assert!(matches!(
            s.status(now + Duration::from_secs(60)),
            Status::Disconnected
        ));
    }
}
