//! Test-only commit-last checkpoint on the actual private-store interface.
//! The supplied settlement and recount evidence are synthetic. Nothing here
//! admits a provider request, touches a user's history, or restores a grant.

use crate::private_store::{new_id, Domain, PrivateStore, StoreError};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, HashMap};

type Digest = [u8; 32];
const SCHEMA: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Head {
    revision: u64,
    digest: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage {
    schema: u32,
    chat: [u8; 16],
    before: Head,
    request_binding: Digest,
    summary: String,
}

#[derive(Clone, Copy)]
struct Qualified {
    stage_digest: Digest,
    request_binding: Digest,
    rebuilt_context: Digest,
    settlement_receipt: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Record {
    Prepared(Stage),
    Committed {
        schema: u32,
        chat: [u8; 16],
        stage_id: String,
        stage_digest: Digest,
        after: Head,
        settlement_receipt: Digest,
    },
}

fn encode(record: &Record) -> Result<Vec<u8>, StoreError> {
    serde_json::to_vec(record).map_err(|_| StoreError::Corrupt)
}

fn stage_record(record: &Stage) -> Result<(), StoreError> {
    if record.schema != SCHEMA
        || record.before.revision == u64::MAX
        || record.summary.trim().is_empty()
        || record.summary.len() > 16 * 1024
        || record.request_binding == [0; 32]
        || record
            .summary
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(StoreError::Corrupt);
    }
    Ok(())
}

fn persist_stage(store: &mut PrivateStore, stage: Stage) -> Result<String, StoreError> {
    stage_record(&stage)?;
    let id = new_id()?;
    let record = encode(&Record::Prepared(stage))?;
    store.append(&id, &record)?;
    Ok(id)
}

fn recovered_head(
    store: &PrivateStore,
    chat: [u8; 16],
    original: Head,
) -> Result<Head, StoreError> {
    let mut proposals = HashMap::new();
    let mut commits = BTreeMap::new();
    for (id, bytes) in store.records()? {
        match serde_json::from_slice::<Record>(&bytes).map_err(|_| StoreError::Corrupt)? {
            Record::Prepared(stage) => {
                stage_record(&stage)?;
                proposals.insert(id, (stage, Digest::from(Sha256::digest(&bytes))));
            }
            Record::Committed {
                schema,
                chat: owner,
                stage_id,
                stage_digest,
                after,
                settlement_receipt,
            } if owner == chat => {
                if schema != SCHEMA
                    || settlement_receipt == [0; 32]
                    || after.digest == [0; 32]
                    || commits
                        .insert(after.revision, (stage_id, stage_digest, after))
                        .is_some()
                {
                    return Err(StoreError::Corrupt);
                }
            }
            Record::Committed { .. } => {}
        }
    }
    let mut head = original;
    for (_, (id, hash, after)) in commits {
        let (stage, actual) = proposals.get(&id).ok_or(StoreError::Corrupt)?;
        if stage.chat != chat
            || *actual != hash
            || stage.before != head
            || head.revision.checked_add(1) != Some(after.revision)
        {
            return Err(StoreError::Corrupt);
        }
        head = after;
    }
    Ok(head)
}

fn commit_stage(
    store: &mut PrivateStore,
    chat: [u8; 16],
    original: Head,
    stage_id: &str,
    qualified: Qualified,
) -> Result<Head, StoreError> {
    let bytes = store.read(stage_id)?;
    let Record::Prepared(stage) =
        serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?
    else {
        return Err(StoreError::Corrupt);
    };
    stage_record(&stage)?;
    let stage_digest: Digest = Sha256::digest(&bytes).into();
    if stage.chat != chat
        || stage.before != recovered_head(store, chat, original)?
        || stage_digest != qualified.stage_digest
        || stage.request_binding != qualified.request_binding
        || qualified.settlement_receipt == [0; 32]
        || qualified.rebuilt_context == [0; 32]
    {
        return Err(StoreError::Conflict);
    }
    let after = Head {
        revision: stage.before.revision + 1,
        digest: qualified.rebuilt_context,
    };
    let id = new_id()?;
    let record = encode(&Record::Committed {
        schema: SCHEMA,
        chat,
        stage_id: stage_id.to_owned(),
        stage_digest,
        after,
        settlement_receipt: qualified.settlement_receipt,
    })?;
    let append = store.append(&id, &record);
    // A failed write acknowledgement is not evidence either way. Re-read the
    // exact intended record and the independently replayed head before use.
    match (store.read(&id), recovered_head(store, chat, original)) {
        (Ok(actual), Ok(head)) if actual == record && head == after => Ok(after),
        (_, Err(error)) => Err(error),
        _ => Err(append.err().unwrap_or(StoreError::Io)),
    }
}

const CHAT: [u8; 16] = [7; 16];
const ORIGINAL: Head = Head {
    revision: 0,
    digest: [3; 32],
};
const NEXT: Head = Head {
    revision: 1,
    digest: [4; 32],
};
const QUALIFIED: Qualified = Qualified {
    stage_digest: [0; 32],
    request_binding: [1; 32],
    rebuilt_context: NEXT.digest,
    settlement_receipt: [2; 32],
};

fn stage() -> Stage {
    Stage {
        schema: SCHEMA,
        chat: CHAT,
        before: ORIGINAL,
        request_binding: QUALIFIED.request_binding,
        summary: "Synthetic Atlas decision".into(),
    }
}

fn qualify_fixture(store: &PrivateStore, id: &str) -> Qualified {
    Qualified {
        stage_digest: Sha256::digest(store.read(id).unwrap()).into(),
        ..QUALIFIED
    }
}

#[test]
fn staged_summary_is_never_activated_without_commit_and_qualification() {
    let mut store = PrivateStore::memory(Domain::CompactionFixture);
    let id = persist_stage(&mut store, stage()).unwrap();
    assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(ORIGINAL));
    let proof = qualify_fixture(&store, &id);
    let substitute = persist_stage(
        &mut store,
        Stage {
            summary: "Another summary".into(),
            ..stage()
        },
    )
    .unwrap();
    assert_eq!(
        commit_stage(&mut store, CHAT, ORIGINAL, &substitute, proof),
        Err(StoreError::Conflict)
    );
    for bad in [
        Qualified {
            request_binding: [9; 32],
            ..proof
        },
        Qualified {
            settlement_receipt: [0; 32],
            ..proof
        },
        Qualified {
            rebuilt_context: [0; 32],
            ..proof
        },
    ] {
        assert_eq!(
            commit_stage(&mut store, CHAT, ORIGINAL, &id, bad),
            Err(StoreError::Conflict)
        );
    }
    assert_eq!(
        commit_stage(&mut store, [8; 16], ORIGINAL, &id, proof),
        Err(StoreError::Conflict)
    );
    assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(ORIGINAL));
}

#[test]
fn commit_failure_before_and_after_visibility_are_distinct() {
    let mut store = PrivateStore::memory(Domain::CompactionFixture);
    let id = persist_stage(&mut store, stage()).unwrap();
    let proof = qualify_fixture(&store, &id);
    store.fail_next_append_for_test(false);
    assert_eq!(
        commit_stage(&mut store, CHAT, ORIGINAL, &id, proof),
        Err(StoreError::Io)
    );
    assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(ORIGINAL));
    store.fail_next_append_for_test(true);
    assert_eq!(
        commit_stage(&mut store, CHAT, ORIGINAL, &id, proof),
        Ok(NEXT)
    );
    assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(NEXT));
    assert_eq!(
        commit_stage(&mut store, CHAT, ORIGINAL, &id, proof),
        Err(StoreError::Conflict)
    );
}

#[test]
fn invalid_schema_oversize_and_duplicate_commit_fail_closed() {
    let mut store = PrivateStore::memory(Domain::CompactionFixture);
    assert_eq!(
        persist_stage(
            &mut store,
            Stage {
                schema: 99,
                ..stage()
            }
        ),
        Err(StoreError::Corrupt)
    );
    assert_eq!(
        persist_stage(
            &mut store,
            Stage {
                summary: "x".repeat(16 * 1024 + 1),
                ..stage()
            }
        ),
        Err(StoreError::Corrupt)
    );
    let id = persist_stage(&mut store, stage()).unwrap();
    let proof = qualify_fixture(&store, &id);
    commit_stage(&mut store, CHAT, ORIGINAL, &id, proof).unwrap();
    let marker = store
        .records()
        .unwrap()
        .into_iter()
        .find(|(name, _)| name != &id)
        .unwrap()
        .1;
    store.append(&new_id().unwrap(), &marker).unwrap();
    assert_eq!(
        recovered_head(&store, CHAT, ORIGINAL),
        Err(StoreError::Corrupt)
    );
}

#[cfg(windows)]
#[test]
fn isolated_checkpoint_reopens_with_native_private_store() {
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir =
        Scratch(std::env::temp_dir().join(format!("aster-compact-fixture-{}", new_id().unwrap())));
    std::fs::create_dir(&dir.0).unwrap();
    let id = {
        let mut store = PrivateStore::open(&dir.0, Domain::CompactionFixture).unwrap();
        persist_stage(&mut store, stage()).unwrap()
    };
    {
        let mut store = PrivateStore::open(&dir.0, Domain::CompactionFixture).unwrap();
        assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(ORIGINAL));
        let proof = qualify_fixture(&store, &id);
        assert_eq!(
            commit_stage(&mut store, CHAT, ORIGINAL, &id, proof),
            Ok(NEXT)
        );
    }
    let store = PrivateStore::open(&dir.0, Domain::CompactionFixture).unwrap();
    assert_eq!(recovered_head(&store, CHAT, ORIGINAL), Ok(NEXT));
}
