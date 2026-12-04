//! A session-local Drive page, opaque renderer handles and bounded navigation.
use crate::{
    drive_api::{search_term, File, FileSummary, Filter, Kind, Page, Preview},
    google_oauth::{Cancellation, Result, Token},
};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;

const MAX_TRAIL: usize = 12;
const MAX_PAGES: usize = 50;

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Intent {
    Connect {},
    Disconnect {},
    MyDrive {},
    Search { query: String },
    OpenFolder { list_id: String, index: usize },
    Up { list_id: String },
    Next { list_id: String },
    Previous { list_id: String },
    Preview { list_id: String, index: usize },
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
    Connected { account: String, expires_in: u64 },
    SignInFailed { reason: &'static str },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Listing {
    list_id: String,
    location: String,
    files: Vec<FileSummary>,
    page: usize,
    can_up: bool,
    has_previous: bool,
    has_next: bool,
    incomplete: bool,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Reply {
    Status { status: Status },
    Listing { listing: Listing },
    Preview { preview: Preview },
}

pub(crate) struct Navigation {
    pub(crate) filter: Filter,
    parents: Vec<Filter>,
    pages: Vec<Option<String>>,
}

impl Navigation {
    fn first(filter: Filter, parents: Vec<Filter>) -> Self {
        Self {
            filter,
            parents,
            pages: vec![None],
        }
    }

    pub(crate) fn cursor(&self) -> Option<&str> {
        self.pages.last().and_then(|token| token.as_deref())
    }
}

struct CurrentPage {
    handle: String,
    navigation: Navigation,
    files: Vec<File>,
    next: Option<String>,
}

enum Phase {
    Disconnected,
    AwaitingBrowser(Instant),
    Connected {
        account: String,
        expires: Instant,
        token: Arc<Token>,
    },
    SignInFailed(&'static str),
}

pub(crate) struct Session {
    phase: Phase,
    cancellation: watch::Sender<bool>,
    page: Option<CurrentPage>,
    sequence: u64,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            phase: Phase::Disconnected,
            cancellation: watch::channel(false).0,
            page: None,
            sequence: 0,
        }
    }
}

fn remaining(expires: Instant, now: Instant) -> u64 {
    let duration = expires.saturating_duration_since(now);
    duration.as_secs() + u64::from(duration.subsec_nanos() != 0)
}

impl Session {
    pub(crate) fn status(&mut self, now: Instant) -> Status {
        self.prune(now);
        match &self.phase {
            Phase::Disconnected => Status::Disconnected,
            Phase::AwaitingBrowser(expiry) => Status::AwaitingBrowser {
                expires_in: remaining(*expiry, now),
            },
            Phase::Connected {
                account, expires, ..
            } => Status::Connected {
                account: account.clone(),
                expires_in: remaining(*expires, now),
            },
            Phase::SignInFailed(reason) => Status::SignInFailed { reason },
        }
    }

    pub(crate) fn disconnect(&mut self) {
        self.phase = Phase::Disconnected;
        self.page = None;
        self.cancellation.send_replace(true);
        self.cancellation = watch::channel(false).0;
    }

    pub(crate) fn prune(&mut self, now: Instant) {
        match self.phase {
            Phase::Connected { expires, .. } if now >= expires => self.disconnect(),
            Phase::AwaitingBrowser(expires) if now >= expires => {
                self.disconnect();
                self.phase = Phase::SignInFailed("google_sign_in_expired");
            }
            _ => {}
        }
    }

    pub(crate) fn begin(&mut self, now: Instant) -> Result<Cancellation> {
        self.prune(now);
        match self.phase {
            Phase::Disconnected | Phase::SignInFailed(_) => Ok(self.cancellation.subscribe()),
            _ => Err("drive_already_active"),
        }
    }

    pub(crate) fn current(&mut self, cancellation: &Cancellation, now: Instant) -> Result<()> {
        self.prune(now);
        if *cancellation.borrow() {
            return Err("drive_cancelled");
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
            return Err("drive_already_active");
        }
        if now >= expires {
            return Err("google_sign_in_expired");
        }
        self.phase = Phase::AwaitingBrowser(expires);
        Ok(self.status(now))
    }

    pub(crate) fn finish_sign_in(
        &mut self,
        cancellation: &Cancellation,
        outcome: Result<(Token, String)>,
        started: Instant,
        now: Instant,
    ) -> Result<()> {
        self.current(cancellation, now)?;
        if !matches!(self.phase, Phase::AwaitingBrowser(_)) {
            return Err("drive_cancelled");
        }
        match outcome {
            Ok((token, account)) if now < started + Duration::from_secs(token.expires_in) => {
                self.phase = Phase::Connected {
                    account,
                    expires: started + Duration::from_secs(token.expires_in),
                    token: Arc::new(token),
                };
            }
            other => {
                self.disconnect();
                self.phase = Phase::SignInFailed(other.err().unwrap_or("google_sign_in_expired"));
            }
        }
        Ok(())
    }

    pub(crate) fn access(&mut self, now: Instant) -> Result<(Cancellation, Arc<Token>)> {
        self.prune(now);
        match &self.phase {
            Phase::Connected { token, .. } => {
                Ok((self.cancellation.subscribe(), Arc::clone(token)))
            }
            _ => Err("drive_not_connected"),
        }
    }

    fn page(&self, handle: &str) -> Result<&CurrentPage> {
        self.page
            .as_ref()
            .filter(|page| page.handle == handle)
            .ok_or("drive_selection_expired")
    }

    pub(crate) fn root(&self) -> Navigation {
        Navigation::first(
            Filter::Folder {
                id: "root".into(),
                name: "My Drive".into(),
            },
            Vec::new(),
        )
    }

    pub(crate) fn search(&self, query: &str) -> Result<Navigation> {
        Ok(Navigation::first(
            Filter::Filename(search_term(query)?.to_owned()),
            Vec::new(),
        ))
    }

    pub(crate) fn folder(&self, handle: &str, index: usize) -> Result<Navigation> {
        let page = self.page(handle)?;
        let file = page
            .files
            .get(index)
            .filter(|file| file.summary.kind == Kind::Folder)
            .ok_or("drive_selection_expired")?;
        let mut parents = page.navigation.parents.clone();
        if parents.len() >= MAX_TRAIL {
            return Err("drive_folder_limit");
        }
        parents.push(page.navigation.filter.clone());
        Ok(Navigation::first(
            Filter::Folder {
                id: file.id.clone(),
                name: file.summary.name.clone(),
            },
            parents,
        ))
    }

    pub(crate) fn up(&self, handle: &str) -> Result<Navigation> {
        let mut parents = self.page(handle)?.navigation.parents.clone();
        let filter = parents.pop().ok_or("drive_selection_expired")?;
        Ok(Navigation::first(filter, parents))
    }

    pub(crate) fn turn(&self, handle: &str, next: bool) -> Result<Navigation> {
        let current = self.page(handle)?;
        let mut pages = current.navigation.pages.clone();
        if next && pages.len() < MAX_PAGES {
            pages.push(Some(current.next.clone().ok_or("drive_selection_expired")?));
        } else if !next && pages.len() > 1 {
            pages.pop();
        } else {
            return Err("drive_selection_expired");
        }
        Ok(Navigation {
            filter: current.navigation.filter.clone(),
            parents: current.navigation.parents.clone(),
            pages,
        })
    }

    pub(crate) fn file(&self, handle: &str, index: usize) -> Result<File> {
        self.page(handle)?
            .files
            .get(index)
            .filter(|file| file.summary.preview_available)
            .cloned()
            .ok_or("drive_preview_unavailable")
    }

    pub(crate) fn finish_read<T>(
        &mut self,
        cancellation: &Cancellation,
        outcome: Result<T>,
        now: Instant,
    ) -> Result<T> {
        self.current(cancellation, now)?;
        if matches!(outcome, Err("drive_reconnect_required")) {
            self.disconnect();
        }
        outcome
    }

    pub(crate) fn publish(&mut self, navigation: Navigation, page: Page) -> Result<Reply> {
        let reached_limit = navigation.pages.len() == MAX_PAGES && page.next.is_some();
        if page
            .next
            .as_ref()
            .is_some_and(|next| navigation.pages.iter().flatten().any(|seen| seen == next))
        {
            return Err("drive_response_invalid");
        }
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or("drive_service_unavailable")?;
        let list_id = self.sequence.to_string();
        let listing = Listing {
            list_id: list_id.clone(),
            location: navigation.filter.label(),
            files: page.files.iter().map(|file| file.summary.clone()).collect(),
            page: navigation.pages.len(),
            can_up: !navigation.parents.is_empty(),
            has_previous: navigation.pages.len() > 1,
            has_next: page.next.is_some() && !reached_limit,
            incomplete: page.incomplete || reached_limit,
        };
        self.page = Some(CurrentPage {
            handle: list_id,
            navigation,
            files: page.files,
            next: page.next,
        });
        Ok(Reply::Listing { listing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive_api::tests::{file_fixture, token_fixture};
    use serde_json::{json, Value};

    const IDENTITY: &str = "drive-fixture@example.test";

    fn start(state: &mut Session, now: Instant) -> Cancellation {
        let cancellation = state.begin(now).unwrap();
        let status = state
            .wait_for_browser(&cancellation, now + Duration::from_secs(180), now)
            .unwrap();
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({"state":"awaitingBrowser","expiresIn":180})
        );
        cancellation
    }

    fn connect(state: &mut Session, now: Instant) -> Cancellation {
        let cancellation = start(state, now);
        state
            .finish_sign_in(
                &cancellation,
                Ok((token_fixture(), IDENTITY.into())),
                now,
                now,
            )
            .unwrap();
        assert_eq!(
            serde_json::to_value(state.status(now)).unwrap(),
            json!({"state":"connected","expiresIn":3600,"account":IDENTITY})
        );
        cancellation
    }

    fn page(file: File, next: Option<&str>) -> Page {
        Page {
            files: vec![file],
            next: next.map(str::to_owned),
            incomplete: false,
        }
    }

    fn listing(reply: Reply) -> Value {
        serde_json::to_value(reply).unwrap()["listing"].clone()
    }

    #[test]
    fn drive_ipc_rejects_paths_access_tokens_raw_cursors_and_write_intents() {
        for valid in [
            json!({"kind":"connect"}),
            json!({"kind":"myDrive"}),
            json!({"kind":"openFolder","listId":"2","index":0}),
            json!({"kind":"search","query":"Invoice"}),
            json!({"kind":"next","listId":"2"}),
        ] {
            assert!(serde_json::from_value::<Intent>(valid).is_ok());
        }
        for invalid in [
            json!({"kind":"connect","token":"fixture"}),
            json!({"kind":"preview","listId":"2","index":0,"fileId":"other"}),
            json!({"kind":"myDrive","path":"F:/Documents"}),
            json!({"kind":"next","listId":"2","pageToken":"external-token"}),
            json!({"kind":"disconnect","account":"other"}),
            json!({"kind":"delete"}),
            json!({"kind":"share"}),
        ] {
            assert!(serde_json::from_value::<Intent>(invalid).is_err());
        }
    }

    #[test]
    fn drive_pagination_and_folder_navigation_use_current_handle_and_keep_tokens_private() {
        let now = Instant::now();
        let mut session = Session::default();
        connect(&mut session, now);
        let folder = file_fixture("folder-id", "application/vnd.google-apps.folder", false);
        let root = session.root();
        let first = listing(
            session
                .publish(root, page(folder.clone(), Some("next-page-token")))
                .unwrap(),
        );
        assert_eq!(first["location"], "My Drive");
        assert_eq!(first["page"], 1);
        assert_eq!(first["hasNext"], true);
        assert!(!first.to_string().contains("folder-id"));
        assert!(!first.to_string().contains("next-page-token"));
        let request = session.turn("1", true).unwrap();
        assert_eq!(request.cursor(), Some("next-page-token"));
        let second = listing(
            session
                .publish(request, page(folder.clone(), None))
                .unwrap(),
        );
        assert_eq!(second["page"], 2);
        assert_eq!(second["hasPrevious"], true);
        assert!(session.folder("1", 0).is_err());
        assert!(session.folder("2", 1).is_err());
        assert!(session.file("2", 0).is_err());
        let previous = session.turn("2", false).unwrap();
        assert_eq!(previous.cursor(), None);
        let folder_request = session.folder("2", 0).unwrap();
        assert!(matches!(&folder_request.filter,Filter::Folder{id,..} if id=="folder-id"));
        let leaf = file_fixture("leaf", "text/plain", true);
        let contents = listing(session.publish(folder_request, page(leaf, None)).unwrap());
        assert_eq!(contents["canUp"], true);
        assert_eq!(session.file("3", 0).unwrap().id, "leaf");
        assert!(session.folder("3", 0).is_err());
        let back = session.up("3").unwrap();
        assert!(matches!(&back.filter,Filter::Folder{id,..} if id=="root"));
        assert_eq!(back.cursor(), None);
    }

    #[test]
    fn drive_failed_or_looping_page_keeps_last_verified_selection() {
        let now = Instant::now();
        let mut session = Session::default();
        let cancellation = connect(&mut session, now);
        let file = file_fixture("report", "text/plain", true);
        let root = session.root();
        assert!(session
            .publish(root, page(file.clone(), Some("page-two")))
            .is_ok());
        let failure = session.finish_read::<Page>(&cancellation, Err("drive_rate_limited"), now);
        assert!(matches!(failure, Err("drive_rate_limited")));
        assert_eq!(session.file("1", 0).unwrap().id, "report");
        let next = session.turn("1", true).unwrap();
        assert!(matches!(
            session.publish(next, page(file, Some("page-two"))),
            Err("drive_response_invalid")
        ));
        assert_eq!(session.file("1", 0).unwrap().id, "report");
        assert!(session.file("2", 0).is_err());
    }

    #[test]
    fn drive_navigation_limits_expansion_and_partial_pages_are_signalled() {
        let now = Instant::now();
        let mut session = Session::default();
        connect(&mut session, now);
        let file = file_fixture("folder", "application/vnd.google-apps.folder", false);
        let mut request = session.root();
        request.parents = vec![request.filter.clone(); MAX_TRAIL];
        request.pages = (0..MAX_PAGES).map(|i| Some(format!("page-{i}"))).collect();
        let current = listing(
            session
                .publish(request, page(file, Some("last-token")))
                .unwrap(),
        );
        assert_eq!(current["page"], MAX_PAGES);
        assert_eq!(current["hasNext"], false);
        assert_eq!(current["incomplete"], true);
        assert!(session.turn("1", true).is_err());
        assert!(matches!(session.folder("1", 0), Err("drive_folder_limit")));
    }

    #[test]
    fn drive_expiry_disconnect_and_revocation_discard_pending_and_existing_authority() {
        let now = Instant::now();
        let mut session = Session::default();
        assert!(session.access(now).is_err());
        let old = start(&mut session, now);
        session.disconnect();
        let valid = connect(&mut session, now);
        assert_eq!(
            session.finish_sign_in(
                &old,
                Ok((token_fixture(), "old@example.test".into())),
                now,
                now
            ),
            Err("drive_cancelled")
        );
        assert!(matches!(
            session.finish_read::<Page>(&valid, Err("drive_reconnect_required"), now),
            Err("drive_reconnect_required")
        ));
        assert!(session.access(now).is_err());
        let expired = connect(&mut session, now);
        assert_eq!(
            session.finish_read(&expired, Ok(()), now + Duration::from_secs(3_600)),
            Err("drive_cancelled")
        );
        let pending = start(&mut session, now);
        assert!(matches!(
            session.status(now + Duration::from_secs(180)),
            Status::SignInFailed {
                reason: "google_sign_in_expired"
            }
        ));
        assert!(*pending.borrow());
    }
}
