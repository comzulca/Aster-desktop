//! Local project metadata only. No file paths, disclosure, model context or provider access.
use crate::{
    history::ProjectHistory,
    private_store::{new_id, Domain, PrivateStore, StoreError},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};
use zeroize::Zeroizing;

const MAX_PROJECTS: usize = 64;
const MAX_LINKS: usize = 512;
const MAX_EVENTS: usize = 1024;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ProjectWriteError {
    Store(StoreError),
    LinksFull,
    JournalFull,
}

impl ProjectWriteError {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Store(error) => error.code(),
            Self::LinksFull => "project_assignment_capacity",
            Self::JournalFull => "project_journal_capacity",
        }
    }
}

impl From<StoreError> for ProjectWriteError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Project {
    id: String,
    name: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    revision: u64,
    projects: Vec<Project>,
    assignments: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateIntent {
    pub expected_revision: u64,
    pub name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AssignIntent {
    pub expected_revision: u64,
    pub conversation_id: String,
    pub project_id: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "operation", deny_unknown_fields)]
enum Change {
    Create(Project),
    Assign {
        conversation: String,
        project: Option<String>,
    },
    AssignReplacingRetired {
        retired: String,
        conversation: String,
        project: String,
    },
}

impl Change {
    fn version(&self) -> u32 {
        match self {
            Self::Create(_) | Self::Assign { .. } => 1,
            Self::AssignReplacingRetired { .. } => 2,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    version: u32,
    revision: u64,
    previous: String,
    change: Change,
}

fn valid_id(id: &str) -> bool {
    crate::admission::opaque_id(id)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && name.chars().count() <= 80
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
}

impl Snapshot {
    fn apply(&mut self, change: &Change) -> Result<(), StoreError> {
        match change {
            Change::Create(project) => {
                if !valid_id(&project.id) || !valid_name(&project.name) {
                    return Err(StoreError::Denied);
                }
                if self.projects.len() >= MAX_PROJECTS {
                    return Err(StoreError::Capacity);
                }
                if self.projects.iter().any(|item| {
                    item.id == project.id || item.name.to_lowercase() == project.name.to_lowercase()
                }) {
                    return Err(StoreError::Conflict);
                }
                self.projects.push(project.clone());
            }
            Change::Assign {
                conversation,
                project,
            } => {
                if !valid_id(conversation) {
                    return Err(StoreError::Denied);
                }
                if let Some(project) = project {
                    if !self.projects.iter().any(|item| item.id == *project) {
                        return Err(StoreError::Denied);
                    }
                    if self.assignments.len() >= MAX_LINKS
                        && !self.assignments.contains_key(conversation)
                    {
                        return Err(StoreError::Capacity);
                    }
                    self.assignments
                        .insert(conversation.clone(), project.clone());
                } else {
                    self.assignments.remove(conversation);
                }
            }
            Change::AssignReplacingRetired {
                retired,
                conversation,
                project,
            } => {
                // Replay validates the shape of the authenticated event, not the
                // current history view. The live host verifies the tombstone
                // before appending this event; v1 admission remains unchanged.
                if self.assignments.len() != MAX_LINKS
                    || retired == conversation
                    || !valid_id(retired)
                    || !valid_id(conversation)
                    || !self.assignments.contains_key(retired)
                    || self.assignments.contains_key(conversation)
                    || !self.projects.iter().any(|item| item.id == *project)
                {
                    return Err(StoreError::Denied);
                }
                self.assignments.remove(retired);
                self.assignments
                    .insert(conversation.clone(), project.clone());
            }
        }
        Ok(())
    }

    // Retired and unknown conversation IDs are not returned to the renderer.
    pub(crate) fn visible_for(mut self, history: &ProjectHistory<'_>) -> Self {
        self.assignments.retain(|id, _| history.is_live(id));
        self
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub struct Projects {
    store: PrivateStore,
    current: Snapshot,
    head: String,
}

impl Projects {
    pub fn open(base: &Path) -> Result<Self, StoreError> {
        Self::restore(PrivateStore::open(base, Domain::Projects)?)
    }

    fn replay(store: &PrivateStore) -> Result<(Snapshot, String), StoreError> {
        let records = store.records()?;
        if records.len() > MAX_EVENTS {
            return Err(StoreError::Capacity);
        }
        let mut ordered = BTreeMap::new();
        for (_, bytes) in records {
            let bytes = Zeroizing::new(bytes);
            let record: Record = serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
            let digest = digest(&bytes);
            if record.version != record.change.version()
                || ordered.insert(record.revision, (record, digest)).is_some()
            {
                return Err(StoreError::Corrupt);
            }
        }
        let mut current = Snapshot::default();
        let mut head = String::new();
        for (revision, (record, digest)) in ordered {
            if revision != current.revision + 1 || record.previous != head {
                return Err(StoreError::Corrupt);
            }
            current
                .apply(&record.change)
                .map_err(|_| StoreError::Corrupt)?;
            current.revision = revision;
            head = digest;
        }
        Ok((current, head))
    }

    fn restore(store: PrivateStore) -> Result<Self, StoreError> {
        let (current, head) = Self::replay(&store)?;
        Ok(Self {
            store,
            current,
            head,
        })
    }

    pub fn snapshot(&self) -> Result<Snapshot, StoreError> {
        let (current, head) = Self::replay(&self.store)?;
        if current.revision != self.current.revision || head != self.head {
            return Err(StoreError::Corrupt);
        }
        Ok(self.current.clone())
    }

    pub(crate) fn create(&mut self, input: CreateIntent) -> Result<Snapshot, ProjectWriteError> {
        let next = self.at_revision(input.expected_revision)?;
        self.commit(
            next,
            Change::Create(Project {
                id: new_id()?,
                name: input.name,
            }),
        )
    }

    pub(crate) fn assign(
        &mut self,
        input: AssignIntent,
        history: &ProjectHistory<'_>,
    ) -> Result<Snapshot, ProjectWriteError> {
        let next = self.at_revision(input.expected_revision)?;
        let conversation = input.conversation_id;
        if !valid_id(&conversation) || !history.is_live(&conversation) {
            return Err(StoreError::Denied.into());
        }
        let change = match input.project_id {
            Some(project) => {
                if !next.projects.iter().any(|item| item.id == project) {
                    return Err(StoreError::Denied.into());
                }
                if next.assignments.len() == MAX_LINKS
                    && !next.assignments.contains_key(&conversation)
                {
                    // Only reclaim one known tombstone, chosen deterministically
                    // by BTreeMap order. Do not spend journal events on cleanup.
                    let retired = next
                        .assignments
                        .keys()
                        .find(|id| history.is_retired(id))
                        .ok_or(ProjectWriteError::LinksFull)?
                        .clone();
                    Change::AssignReplacingRetired {
                        retired,
                        conversation,
                        project,
                    }
                } else {
                    Change::Assign {
                        conversation,
                        project: Some(project),
                    }
                }
            }
            None => Change::Assign {
                conversation,
                project: None,
            },
        };
        self.commit(next, change)
    }

    fn at_revision(&self, expected: u64) -> Result<Snapshot, StoreError> {
        let next = self.snapshot()?;
        if next.revision != expected {
            return Err(StoreError::Conflict);
        }
        Ok(next)
    }

    fn commit(
        &mut self,
        mut next: Snapshot,
        change: Change,
    ) -> Result<Snapshot, ProjectWriteError> {
        next.apply(&change)?;
        if next.assignments == self.current.assignments
            && next.projects.len() == self.current.projects.len()
        {
            return Ok(next);
        }
        if next.revision >= MAX_EVENTS as u64 {
            return Err(ProjectWriteError::JournalFull);
        }
        next.revision += 1;
        let record = Record {
            version: change.version(),
            revision: next.revision,
            previous: self.head.clone(),
            change,
        };
        let bytes = Zeroizing::new(serde_json::to_vec(&record).map_err(|_| StoreError::Corrupt)?);
        self.store.append(&new_id()?, &bytes).map_err(|error| {
            if error == StoreError::Capacity {
                ProjectWriteError::JournalFull
            } else {
                error.into()
            }
        })?;
        self.head = digest(&bytes);
        self.current = next;
        Ok(self.current.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn create(name: &str, expected_revision: u64) -> CreateIntent {
        CreateIntent {
            expected_revision,
            name: name.to_owned(),
        }
    }

    #[test]
    fn restores_project_and_assignment_without_affecting_conversation_records() {
        let mut projects = Projects::restore(PrivateStore::memory(Domain::Projects)).unwrap();
        let created = projects.create(create("Atlas", 0)).unwrap();
        let id = created.projects[0].id.clone();
        let conversation = "a".repeat(32);
        let retired = HashSet::new();
        let history = ProjectHistory::fixture([conversation.as_str()], &retired);
        projects
            .assign(assignment(1, &conversation, &id), &history)
            .unwrap();
        let restored = Projects::restore(projects.store)
            .unwrap()
            .snapshot()
            .unwrap();
        assert_eq!(restored.projects[0].name, "Atlas");
        assert_eq!(restored.assignments.get(&conversation), Some(&id));
    }

    #[test]
    fn rejects_duplicate_invalid_and_stale_proposals() {
        let mut projects = Projects::restore(PrivateStore::memory(Domain::Projects)).unwrap();
        projects.create(create("Atlas", 0)).unwrap();
        assert_eq!(
            projects.create(create("atlas", 1)).err(),
            Some(ProjectWriteError::Store(StoreError::Conflict))
        );
        assert_eq!(
            projects.create(create("  ", 1)).err(),
            Some(ProjectWriteError::Store(StoreError::Denied))
        );
        assert_eq!(
            projects.create(create("Other", 0)).err(),
            Some(ProjectWriteError::Store(StoreError::Conflict))
        );
        assert_eq!(projects.snapshot().unwrap().revision, 1);
        assert!(serde_json::from_value::<CreateIntent>(serde_json::json!({
            "expectedRevision": 1, "name": "Other", "path": "not an IPC field"
        }))
        .is_err());
    }
    fn assignment(revision: u64, conversation: &str, project: &str) -> AssignIntent {
        AssignIntent {
            expected_revision: revision,
            conversation_id: conversation.to_owned(),
            project_id: Some(project.to_owned()),
        }
    }

    const PROJECT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const OTHER_PROJECT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn conversation_ids(count: usize) -> Vec<String> {
        (0..count).map(|i| format!("{i:032x}")).collect()
    }

    fn seed_log(
        mut store: PrivateStore,
        ids: &[String],
        extra_reassignments: usize,
    ) -> PrivateStore {
        let mut revision = 0;
        let mut previous = String::new();
        let mut append = |change| {
            revision += 1;
            let record = Record {
                version: 1,
                revision,
                previous: previous.clone(),
                change,
            };
            let bytes = serde_json::to_vec(&record).unwrap();
            store.append(&new_id().unwrap(), &bytes).unwrap();
            previous = digest(&bytes);
        };
        append(Change::Create(Project {
            id: PROJECT.to_owned(),
            name: "Atlas".into(),
        }));
        append(Change::Create(Project {
            id: OTHER_PROJECT.to_owned(),
            name: "Notes".into(),
        }));
        for id in ids {
            append(Change::Assign {
                conversation: id.clone(),
                project: Some(PROJECT.to_owned()),
            });
        }
        for i in 0..extra_reassignments {
            let project = if i % 2 == 0 { OTHER_PROJECT } else { PROJECT };
            append(Change::Assign {
                conversation: ids[0].clone(),
                project: Some(project.to_owned()),
            });
        }
        store
    }

    fn seeded(ids: &[String], extra_reassignments: usize) -> Projects {
        Projects::restore(seed_log(
            PrivateStore::memory(Domain::Projects),
            ids,
            extra_reassignments,
        ))
        .unwrap()
    }

    #[test]
    fn accepts_link_512_and_preserves_all_512_live_links_on_denial_of_link_513() {
        let ids = conversation_ids(MAX_LINKS + 1);
        let retired = HashSet::new();
        let history = ProjectHistory::fixture(ids.iter().map(String::as_str), &retired);
        let mut projects = seeded(&ids[..MAX_LINKS - 1], 0);
        let rev = projects.snapshot().unwrap().revision;
        let last = projects
            .assign(assignment(rev, &ids[MAX_LINKS - 1], PROJECT), &history)
            .unwrap();
        assert_eq!(last.revision, rev + 1);
        assert_eq!(last.assignments.len(), MAX_LINKS);
        assert_eq!(
            projects
                .assign(
                    assignment(last.revision, &ids[MAX_LINKS], OTHER_PROJECT),
                    &history
                )
                .err(),
            Some(ProjectWriteError::LinksFull)
        );
        assert_eq!(projects.snapshot().unwrap().assignments, last.assignments);
        assert_eq!(projects.snapshot().unwrap().revision, last.revision);
    }

    #[test]
    fn verified_tombstone_reclaims_one_slot_without_rewriting_v1_or_restoring_removed_ids() {
        let ids = conversation_ids(MAX_LINKS + 1);
        let mut projects = seeded(&ids[..MAX_LINKS], 0);
        let rev = projects.snapshot().unwrap().revision;
        let previous: BTreeMap<_, _> = projects.store.records().unwrap().into_iter().collect();
        let retired = HashSet::from([ids[0].clone(), ids[1].clone()]);
        let history = ProjectHistory::fixture(ids[2..].iter().map(String::as_str), &retired);
        let before = projects.snapshot().unwrap();
        assert!(before.assignments.contains_key(&ids[0]));
        assert!(!before
            .visible_for(&history)
            .assignments
            .contains_key(&ids[0]));
        // Restart after retirement and before the desired write. The Projects
        // read itself has never attempted to rewrite or clean a journal.
        projects = Projects::restore(projects.store).unwrap();
        assert_eq!(
            projects
                .assign(
                    assignment(rev - 1, &ids[MAX_LINKS], OTHER_PROJECT),
                    &history
                )
                .err(),
            Some(ProjectWriteError::Store(StoreError::Conflict))
        );
        assert_eq!(
            projects
                .assign(assignment(rev, &ids[0], OTHER_PROJECT), &history)
                .err(),
            Some(ProjectWriteError::Store(StoreError::Denied))
        );
        assert_eq!(
            projects
                .assign(assignment(rev, &ids[MAX_LINKS], "not-a-project"), &history)
                .err(),
            Some(ProjectWriteError::Store(StoreError::Denied))
        );
        assert_eq!(projects.store.records().unwrap().len(), previous.len());
        let after = projects
            .assign(assignment(rev, &ids[MAX_LINKS], OTHER_PROJECT), &history)
            .unwrap();
        assert_eq!(after.revision, rev + 1);
        assert!(!after.assignments.contains_key(&ids[0]));
        assert!(after.assignments.contains_key(&ids[1]));
        assert!(!after
            .clone()
            .visible_for(&history)
            .assignments
            .contains_key(&ids[1]));
        let current: BTreeMap<_, _> = projects.store.records().unwrap().into_iter().collect();
        assert_eq!(current.len(), previous.len() + 1);
        for (id, bytes) in previous {
            assert_eq!(current.get(&id), Some(&bytes));
        }
        let record = current
            .values()
            .map(|bytes| serde_json::from_slice::<Record>(bytes).unwrap())
            .find(|record| record.revision == rev + 1)
            .unwrap();
        assert_eq!(record.version, 2);
        assert!(
            matches!(record.change, Change::AssignReplacingRetired { retired, conversation, project }
            if retired == ids[0] && conversation == ids[MAX_LINKS] && project == OTHER_PROJECT)
        );

        let mut reopened = Projects::restore(projects.store).unwrap();
        assert_eq!(reopened.snapshot().unwrap().assignments, after.assignments);
        let no_op = reopened
            .assign(
                assignment(rev + 1, &ids[MAX_LINKS], OTHER_PROJECT),
                &history,
            )
            .unwrap();
        assert_eq!(no_op.revision, rev + 1);
        assert_eq!(reopened.store.records().unwrap().len(), current.len());
    }

    #[test]
    fn unknown_links_are_not_reclaimed_and_journal_full_is_a_separate_denial() {
        let ids = conversation_ids(MAX_LINKS + 1);
        let none = HashSet::new();
        let history = ProjectHistory::fixture([ids[MAX_LINKS].as_str()], &none);
        let mut projects = seeded(&ids[..MAX_LINKS], 0);
        let rev = projects.snapshot().unwrap().revision;
        assert_eq!(
            projects
                .assign(assignment(rev, &ids[MAX_LINKS], OTHER_PROJECT), &history)
                .err(),
            Some(ProjectWriteError::LinksFull)
        );
        assert_eq!(projects.store.records().unwrap().len(), rev as usize);

        let retired = HashSet::from([ids[0].clone()]);
        let history = ProjectHistory::fixture(ids[1..].iter().map(String::as_str), &retired);
        let mut projects = seeded(&ids[..MAX_LINKS], MAX_EVENTS - MAX_LINKS - 2);
        let before = projects.snapshot().unwrap();
        assert_eq!(
            projects
                .assign(
                    assignment(before.revision, &ids[MAX_LINKS], OTHER_PROJECT),
                    &history
                )
                .err(),
            Some(ProjectWriteError::JournalFull)
        );
        assert_eq!(projects.snapshot().unwrap().assignments, before.assignments);
        assert_eq!(projects.store.records().unwrap().len(), MAX_EVENTS);
    }

    #[test]
    fn interrupted_combined_append_is_all_or_nothing_at_fresh_replay() {
        let ids = conversation_ids(MAX_LINKS + 1);
        let retired = HashSet::from([ids[0].clone()]);
        let history = ProjectHistory::fixture(ids[1..].iter().map(String::as_str), &retired);
        for already_committed in [false, true] {
            let mut projects = seeded(&ids[..MAX_LINKS], 0);
            let rev = projects.snapshot().unwrap().revision;
            projects.store.fail_next_append_for_test(already_committed);
            assert_eq!(
                projects
                    .assign(assignment(rev, &ids[MAX_LINKS], OTHER_PROJECT), &history)
                    .err(),
                Some(ProjectWriteError::Store(StoreError::Io))
            );
            if already_committed {
                assert_eq!(projects.snapshot().err(), Some(StoreError::Corrupt));
            }
            let after_restart = Projects::restore(projects.store)
                .unwrap()
                .snapshot()
                .unwrap();
            assert_eq!(
                after_restart.assignments.contains_key(&ids[0]),
                !already_committed
            );
            assert_eq!(
                after_restart.assignments.contains_key(&ids[MAX_LINKS]),
                already_committed
            );
            assert_eq!(after_restart.revision, rev + u64::from(already_committed));
        }
    }

    #[test]
    fn replay_rejects_malformed_replacements_and_legacy_overflow() {
        let ids = conversation_ids(MAX_LINKS + 2);
        let outsider = ids[MAX_LINKS + 1].clone();
        let target = ids[MAX_LINKS].clone();
        let invalid_records = [
            (
                1,
                Change::Assign {
                    conversation: target.clone(),
                    project: Some(PROJECT.to_owned()),
                },
                false,
            ),
            (
                1,
                Change::AssignReplacingRetired {
                    retired: ids[0].clone(),
                    conversation: target.clone(),
                    project: PROJECT.to_owned(),
                },
                false,
            ),
            (
                2,
                Change::AssignReplacingRetired {
                    retired: outsider,
                    conversation: target.clone(),
                    project: PROJECT.to_owned(),
                },
                false,
            ),
            (
                2,
                Change::AssignReplacingRetired {
                    retired: ids[0].clone(),
                    conversation: ids[0].clone(),
                    project: PROJECT.to_owned(),
                },
                false,
            ),
            (
                2,
                Change::AssignReplacingRetired {
                    retired: ids[0].clone(),
                    conversation: ids[1].clone(),
                    project: PROJECT.to_owned(),
                },
                false,
            ),
            (
                2,
                Change::AssignReplacingRetired {
                    retired: ids[0].clone(),
                    conversation: target.clone(),
                    project: "invalid-project".into(),
                },
                false,
            ),
            (
                2,
                Change::AssignReplacingRetired {
                    retired: ids[0].clone(),
                    conversation: target,
                    project: PROJECT.to_owned(),
                },
                true,
            ),
        ];
        for (version, change, corrupt_previous) in invalid_records {
            let mut projects = seeded(&ids[..MAX_LINKS], 0);
            let record = Record {
                version,
                revision: projects.current.revision + 1,
                previous: if corrupt_previous {
                    "broken".into()
                } else {
                    projects.head
                },
                change,
            };
            projects
                .store
                .append(&new_id().unwrap(), &serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert_eq!(
                Projects::restore(projects.store).err(),
                Some(StoreError::Corrupt)
            );
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "isolated Windows acceptance: build and reopen a full DPAPI Projects journal"]
    fn native_projects_v1_and_v2_replay_in_an_isolated_windows_profile() {
        let base =
            std::env::temp_dir().join(format!("aster-project-quota-fixture-{}", new_id().unwrap()));
        std::fs::create_dir(&base).unwrap();
        let result = std::panic::catch_unwind(|| {
            let mut ids = conversation_ids(MAX_LINKS);
            let mut native_history = crate::history::History::open(&base).unwrap();
            let retired = native_history.create(1).unwrap().id;
            let target = native_history.create(2).unwrap().id;
            ids[0] = retired.clone();
            let store = seed_log(
                PrivateStore::open(&base, Domain::Projects).unwrap(),
                &ids,
                0,
            );
            drop(store);
            native_history
                .remove_after_native_confirmation(&retired, 3)
                .unwrap();
            drop(native_history);
            let native_history = crate::history::History::open(&base).unwrap();
            let mut projects = Projects::open(&base).unwrap();
            let rev = projects.snapshot().unwrap().revision;
            let view = native_history.project_history().unwrap();
            let next = projects
                .assign(assignment(rev, &target, OTHER_PROJECT), &view)
                .unwrap();
            assert_eq!(next.revision, rev + 1);
            drop(projects);
            drop(native_history);
            let projects = Projects::open(&base).unwrap();
            let native_history = crate::history::History::open(&base).unwrap();
            let next = projects.snapshot().unwrap();
            assert_eq!(
                next.assignments.get(&target).map(String::as_str),
                Some(OTHER_PROJECT)
            );
            assert!(!next.assignments.contains_key(&retired));
            let visible = next.visible_for(&native_history.project_history().unwrap());
            assert_eq!(visible.assignments.len(), 1);
            let saved = native_history.list().unwrap();
            assert_eq!(saved.len(), 1);
            assert_eq!(saved[0].id, target);
        });
        // Cleanup targets only the freshly generated disposable fixture root.
        std::fs::remove_dir_all(&base).unwrap();
        if let Err(payload) = result {
            std::panic::resume_unwind(payload);
        }
    }
}
