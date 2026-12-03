//! Protected pre-dispatch receipts for one outstanding Slack post per Windows user.
//! The journal stores no message text and cannot reproduce or retry a post.

use crate::private_store::{Domain, PrivateStore, StoreError};
use crate::slack_api::{valid_id, valid_timestamp};
use serde::{Deserialize, Serialize};
use std::future::Future;
#[cfg(windows)]
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Pending {
    pub(crate) operation_id: String,
    pub(crate) workspace_id: String,
    pub(crate) channel_id: String,
}

impl Pending {
    fn valid(&self) -> bool {
        valid_operation_id(&self.operation_id)
            && valid_id(&self.workspace_id, b'T')
            && valid_id(&self.channel_id, b'C')
    }
}

pub(crate) fn valid_operation_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "record", rename_all = "snake_case", deny_unknown_fields)]
enum Record {
    Prepared { pending: Pending },
    Sent { operation_id: String, ts: String },
    Checked { operation_id: String },
}

struct State {
    count: usize,
    pending: Option<Pending>,
}

impl State {
    fn advance(&mut self, record: Record) -> Result<(), StoreError> {
        match record {
            Record::Prepared { pending } if pending.valid() && self.pending.is_none() => {
                self.pending = Some(pending);
            }
            Record::Sent { operation_id, ts }
                if self.matches(&operation_id) && valid_timestamp(&ts) =>
            {
                self.pending = None;
            }
            Record::Checked { operation_id } if self.matches(&operation_id) => {
                self.pending = None;
            }
            _ => return Err(StoreError::Corrupt),
        }
        self.count += 1;
        Ok(())
    }

    fn matches(&self, id: &str) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.operation_id == id)
    }

    fn next_name(&self) -> String {
        format!("{:032x}", self.count + 1)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum DispatchError {
    Journal,
    Unknown,
    Receipt,
}

pub(crate) struct SlackJournal {
    store: PrivateStore,
    state: State,
}

impl SlackJournal {
    #[cfg(windows)]
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        Self::load(PrivateStore::open(path, Domain::SlackReceipts)?)
    }

    fn load(store: PrivateStore) -> Result<Self, StoreError> {
        let mut state = State {
            count: 0,
            pending: None,
        };
        let mut records = store.records()?;
        records.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        for (name, body) in records {
            if name != state.next_name() {
                return Err(StoreError::Corrupt);
            }
            let record = serde_json::from_slice(&body).map_err(|_| StoreError::Corrupt)?;
            state.advance(record)?;
        }
        Ok(Self { store, state })
    }

    pub(crate) fn pending(&self) -> Option<&Pending> {
        self.state.pending.as_ref()
    }

    pub(crate) fn reserve(&mut self, pending: Pending) -> Result<(), StoreError> {
        if self.state.pending.is_some() || !pending.valid() {
            return Err(StoreError::Conflict);
        }
        // Space for both records is required while the existing private store's
        // exclusive lease is held through dispatch and receipt handling.
        if !self.store.has_capacity(Domain::SlackReceipts, 2 * 512, 2)? {
            return Err(StoreError::Capacity);
        }
        self.append(Record::Prepared { pending })
    }

    pub(crate) fn sent(&mut self, id: String, ts: String) -> Result<(), StoreError> {
        if !self.state.matches(&id) || !valid_timestamp(&ts) {
            return Err(StoreError::Conflict);
        }
        self.append(Record::Sent {
            operation_id: id,
            ts,
        })
    }

    pub(crate) fn checked(&mut self, id: String) -> Result<(), StoreError> {
        if !self.state.matches(&id) {
            return Err(StoreError::Conflict);
        }
        self.append(Record::Checked { operation_id: id })
    }

    pub(crate) async fn dispatch<E, F>(
        &mut self,
        pending: Pending,
        post: impl FnOnce() -> F,
    ) -> Result<String, DispatchError>
    where
        F: Future<Output = Result<String, E>>,
    {
        let id = pending.operation_id.clone();
        self.reserve(pending).map_err(|_| DispatchError::Journal)?;
        // Any failure without a verified terminal receipt leaves the intent
        // in the store; there is no implicit re-dispatch.
        let ts = post().await.map_err(|_| DispatchError::Unknown)?;
        self.sent(id, ts.clone())
            .map_err(|_| DispatchError::Receipt)?;
        Ok(ts)
    }

    fn append(&mut self, record: Record) -> Result<(), StoreError> {
        let body = serde_json::to_vec(&record).map_err(|_| StoreError::Corrupt)?;
        self.store.append(&self.state.next_name(), &body)?;
        self.state.advance(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending() -> Pending {
        Pending {
            operation_id: "00000000000000000000000000000042".to_owned(),
            workspace_id: "TTEST01".to_owned(),
            channel_id: "CTEST01".to_owned(),
        }
    }

    fn journal() -> SlackJournal {
        SlackJournal::load(PrivateStore::memory(Domain::SlackReceipts)).unwrap()
    }

    #[test]
    fn interrupted_dispatch_survives_restore_and_conflicting_receipt_is_denied() {
        let mut journal = journal();
        journal.reserve(pending()).unwrap();
        assert_eq!(journal.reserve(pending()), Err(StoreError::Conflict));
        let mut journal = SlackJournal::load(journal.store).unwrap();
        assert_eq!(journal.pending(), Some(&pending()));
        assert_eq!(
            journal.sent("wrong".into(), "100.000001".into()),
            Err(StoreError::Conflict)
        );
        assert_eq!(
            journal.sent(pending().operation_id, "bad timestamp".into()),
            Err(StoreError::Conflict)
        );
        journal.checked(pending().operation_id).unwrap();
        assert!(SlackJournal::load(journal.store)
            .unwrap()
            .pending()
            .is_none());
    }

    #[test]
    fn uncertain_preparation_and_finalisation_restore_conservatively() {
        let mut journal = journal();
        journal.store.fail_next_append_for_test(false);
        assert_eq!(journal.reserve(pending()), Err(StoreError::Io));
        let mut journal = SlackJournal::load(journal.store).unwrap();
        assert!(journal.pending().is_none());

        journal.store.fail_next_append_for_test(true);
        assert_eq!(journal.reserve(pending()), Err(StoreError::Io));
        let mut journal = SlackJournal::load(journal.store).unwrap();
        assert_eq!(journal.pending(), Some(&pending()));

        journal.store.fail_next_append_for_test(false);
        assert_eq!(
            journal.sent(pending().operation_id, "100.000001".into()),
            Err(StoreError::Io)
        );
        let mut journal = SlackJournal::load(journal.store).unwrap();
        assert_eq!(journal.pending(), Some(&pending()));

        journal
            .sent(pending().operation_id, "100.000001".into())
            .unwrap();
        assert!(SlackJournal::load(journal.store)
            .unwrap()
            .pending()
            .is_none());
    }

    #[tokio::test]
    async fn post_runs_once_only_after_durable_intent_and_unknown_blocks_redispatch() {
        use std::cell::Cell;
        use std::future::ready;

        let mut journal = journal();
        let calls = Cell::new(0);
        let offline = || {
            calls.set(calls.get() + 1);
            ready(Err::<String, ()>(()))
        };
        journal.store.fail_next_append_for_test(false);
        assert_eq!(
            journal.dispatch(pending(), offline).await,
            Err(DispatchError::Journal)
        );
        assert_eq!(calls.get(), 0);

        assert_eq!(
            journal.dispatch(pending(), offline).await,
            Err(DispatchError::Unknown)
        );
        assert_eq!(calls.get(), 1);
        let mut journal = SlackJournal::load(journal.store).unwrap();
        assert_eq!(
            journal.dispatch(pending(), offline).await,
            Err(DispatchError::Journal)
        );
        assert_eq!(calls.get(), 1);
        journal.checked(pending().operation_id).unwrap();

        let mut next = pending();
        next.operation_id = "00000000000000000000000000000043".to_owned();
        let submitted = journal
            .dispatch(next, || {
                calls.set(calls.get() + 1);
                ready(Ok::<_, ()>("100.000001".to_owned()))
            })
            .await;
        assert_eq!(submitted, Ok("100.000001".to_owned()));
        assert_eq!(calls.get(), 2);
        assert!(SlackJournal::load(journal.store)
            .unwrap()
            .pending()
            .is_none());
    }

    #[test]
    fn corrupt_sequence_and_unprepared_terminal_fail_closed() {
        let mut journal = journal();
        journal
            .store
            .append(
                "00000000000000000000000000000001",
                br#"{"record":"checked","operation_id":"00000000000000000000000000000042"}"#,
            )
            .unwrap();
        assert!(matches!(
            SlackJournal::load(journal.store),
            Err(StoreError::Corrupt)
        ));

        let mut store = PrivateStore::memory(Domain::SlackReceipts);
        let payload = serde_json::to_vec(&Record::Prepared { pending: pending() }).unwrap();
        store
            .append("00000000000000000000000000000002", &payload)
            .unwrap();
        assert!(matches!(
            SlackJournal::load(store),
            Err(StoreError::Corrupt)
        ));
    }
}
