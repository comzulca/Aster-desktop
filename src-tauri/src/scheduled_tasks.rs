//! Host-owned UTC reminders. Due transitions and acknowledgement are local data.
use crate::private_store::{new_id, Domain, PrivateStore, StoreError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use zeroize::Zeroizing;

const VERSION: u32 = 1;
const MAX_TASKS: usize = 32;
const JOURNAL_VERSION: u32 = 2;
// Rotate at 75% of the segment's design limits (512 records / 512 KiB).
const ROTATE_RECORDS: usize = 384;
const ROTATE_BYTES: usize = 384 * 1024;
const MAX_REVISION: u64 = 9_007_199_254_740_991; // JS exact integer range
const MIN_TIME: u64 = 946_684_800; // 2000-01-01
const MAX_TIME: u64 = 253_402_300_799; // 9999-12-31
const DAY: u64 = 86_400;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Repeat {
    Once,
    Daily,
    Weekly,
}

impl Repeat {
    fn interval(self) -> Option<u64> {
        match self {
            Self::Once => None,
            Self::Daily => Some(DAY),
            Self::Weekly => Some(7 * DAY),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Plan {
    title: String,
    details: String,
    starts_at: u64,
    repeat: Repeat,
}

impl Plan {
    fn valid(&self, now: u64) -> bool {
        self.starts_at > now && self.valid_fields()
    }

    fn valid_fields(&self) -> bool {
        valid_time(self.starts_at)
            && self.starts_at.is_multiple_of(60)
            && !self.title.trim().is_empty()
            && valid_text(&self.title, 80, false)
            && valid_text(&self.details, 2000, true)
    }
}

fn valid_time(value: u64) -> bool {
    (MIN_TIME..=MAX_TIME).contains(&value)
}

fn valid_text(value: &str, maximum: usize, multiline: bool) -> bool {
    value.len() <= maximum * 4
        && value.chars().count() <= maximum
        && !value.chars().any(|character| {
            character.is_control() && !(multiline && matches!(character, '\t' | '\n' | '\r'))
        })
}

fn valid_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Task {
    id: String,
    plan: Plan,
    paused: bool,
    next_at: Option<u64>,
    unread_at: Option<u64>,
}

impl Task {
    fn advance(&mut self, through: u64, notify: bool) {
        let Some(due) = self.next_at.filter(|due| *due <= through) else {
            return;
        };
        let interval = self.plan.repeat.interval();
        let latest = interval.map_or(due, |step| due + ((through - due) / step) * step);
        if notify {
            self.unread_at = Some(latest);
        }
        self.next_at =
            interval.and_then(|step| latest.checked_add(step).filter(|next| valid_time(*next)));
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Snapshot {
    schema_version: u32,
    revision: u64,
    tasks: Vec<Task>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            schema_version: VERSION,
            revision: 0,
            tasks: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct UpdateIntent {
    pub(crate) expected_revision: u64,
    pub(crate) action: Action,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(crate) enum Action {
    Create { plan: Plan },
    Edit { id: String, plan: Plan },
    SetPaused { id: String, paused: bool },
    Remove { id: String },
    Dismiss { id: String, due_at: u64 },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Change {
    Create { id: String, plan: Plan, at: u64 },
    Update { action: Action, at: u64 },
    Deliver { through: u64 },
}

impl Snapshot {
    fn valid_checkpoint(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.schema_version == VERSION
            && self.revision <= MAX_REVISION
            && self.tasks.len() <= MAX_TASKS
            && (self.revision != 0 || self.tasks.is_empty())
            && self.tasks.iter().all(|task| {
                let occurs = |time: u64| {
                    valid_time(time)
                        && time >= task.plan.starts_at
                        && task
                            .plan
                            .repeat
                            .interval()
                            .map_or(time == task.plan.starts_at, |step| {
                                (time - task.plan.starts_at).is_multiple_of(step)
                            })
                };
                valid_id(&task.id)
                    && seen.insert(&task.id)
                    && task.plan.valid_fields()
                    && task.next_at.is_none_or(occurs)
                    && task.unread_at.is_none_or(occurs)
                    && (!task.paused || task.next_at.is_some())
                    && task
                        .unread_at
                        .zip(task.next_at)
                        .is_none_or(|(unread, next)| unread < next)
            })
    }

    fn task(&mut self, id: &str) -> Result<&mut Task, StoreError> {
        self.tasks
            .iter_mut()
            .find(|task| task.id == id)
            .ok_or(StoreError::Denied)
    }

    fn has_due(&self, time: u64) -> bool {
        self.tasks
            .iter()
            .any(|task| !task.paused && task.next_at.is_some_and(|next| next <= time))
    }

    fn apply(&mut self, change: &Change) -> Result<(), StoreError> {
        match change {
            Change::Create { id, plan, at } => {
                if !valid_time(*at)
                    || !valid_id(id)
                    || !plan.valid(*at)
                    || self.tasks.iter().any(|task| task.id == *id)
                {
                    return Err(StoreError::Denied);
                }
                if self.tasks.len() >= MAX_TASKS {
                    return Err(StoreError::Capacity);
                }
                self.tasks.push(Task {
                    id: id.clone(),
                    plan: plan.clone(),
                    paused: false,
                    next_at: Some(plan.starts_at),
                    unread_at: None,
                });
            }
            Change::Update { action, at } if valid_time(*at) => match action {
                Action::Edit { id, plan } if plan.valid(*at) => {
                    let task = self.task(id)?;
                    task.plan = plan.clone();
                    task.next_at = Some(plan.starts_at);
                    task.unread_at = None;
                }
                Action::SetPaused { id, paused } => {
                    let task = self.task(id)?;
                    if task.paused == *paused || task.next_at.is_none() {
                        return Err(StoreError::Denied);
                    }
                    task.paused = *paused;
                    if !paused && task.plan.repeat.interval().is_some() {
                        task.advance(*at, false);
                    }
                }
                Action::Remove { id } => {
                    let index = self
                        .tasks
                        .iter()
                        .position(|task| task.id == *id)
                        .ok_or(StoreError::Denied)?;
                    self.tasks.remove(index);
                }
                Action::Dismiss { id, due_at } => {
                    let task = self.task(id)?;
                    if task.unread_at != Some(*due_at) {
                        return Err(StoreError::Conflict);
                    }
                    task.unread_at = None;
                }
                Action::Create { .. } | Action::Edit { .. } => return Err(StoreError::Denied),
            },
            Change::Deliver { through } if valid_time(*through) && self.has_due(*through) => {
                for task in self.tasks.iter_mut().filter(|task| !task.paused) {
                    task.advance(*through, true);
                }
            }
            _ => return Err(StoreError::Denied),
        }
        Ok(())
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    version: u32,
    revision: u64,
    previous: String,
    change: Change,
}

fn digest(payload: &[u8]) -> String {
    Sha256::digest(payload)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn record_name(revision: u64) -> String {
    format!("{revision:032x}")
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Journal {
    version: u32,
    checkpoint: Snapshot,
    tail: Vec<Record>,
}

fn serialise(value: &impl Serialize) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    serde_json::to_vec(value)
        .map(Zeroizing::new)
        .map_err(|_| StoreError::Corrupt)
}

impl Journal {
    fn at(checkpoint: Snapshot) -> Self {
        Self {
            version: JOURNAL_VERSION,
            checkpoint,
            tail: Vec::new(),
        }
    }

    fn replay(&self) -> Result<(Snapshot, String), StoreError> {
        if self.version != JOURNAL_VERSION
            || !self.checkpoint.valid_checkpoint()
            || self.tail.len() >= ROTATE_RECORDS
            || serialise(&self.tail)?.len() >= ROTATE_BYTES
        {
            return Err(StoreError::Corrupt);
        }
        let mut state = self.checkpoint.clone();
        let mut head = digest(&serialise(&self.checkpoint)?);
        for record in &self.tail {
            if record.version != VERSION
                || record.revision != state.revision + 1
                || record.revision > MAX_REVISION
                || record.previous != head
            {
                return Err(StoreError::Corrupt);
            }
            state
                .apply(&record.change)
                .map_err(|_| StoreError::Corrupt)?;
            state.revision = record.revision;
            head = digest(&serialise(record)?);
        }
        if !state.valid_checkpoint() {
            return Err(StoreError::Corrupt);
        }
        Ok((state, head))
    }
}

pub(crate) struct Scheduler {
    store: PrivateStore,
    current: Snapshot,
    journal: Journal,
    head: String,
    blocked: Option<StoreError>,
    rotation: (usize, usize),
}

impl Scheduler {
    pub(crate) fn open(base: &Path) -> Result<Self, StoreError> {
        Self::restore(PrivateStore::open(base, Domain::ScheduledTasks)?)
    }

    fn restore(store: PrivateStore) -> Result<Self, StoreError> {
        let journal = Self::load_journal(&store)?;
        let (current, head) = journal.replay()?;
        Ok(Self {
            store,
            current,
            journal,
            head,
            blocked: None,
            rotation: (ROTATE_RECORDS, ROTATE_BYTES),
        })
    }

    fn load_journal(store: &PrivateStore) -> Result<Journal, StoreError> {
        if let Some(bytes) = store.schedule_image()? {
            let bytes = Zeroizing::new(bytes);
            return serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt);
        }
        Ok(Journal::at(Self::replay_legacy(store)?))
    }

    fn replay_legacy(store: &PrivateStore) -> Result<Snapshot, StoreError> {
        let mut current = Snapshot::default();
        let mut head = String::new();
        let mut records = store.records()?;
        records.sort_unstable_by(|left, right| left.0.cmp(&right.0));
        for (name, bytes) in records {
            let bytes = Zeroizing::new(bytes);
            let record: Record = serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
            if record.version != VERSION
                || record.revision != current.revision + 1
                || name != record_name(record.revision)
                || record.previous != head
            {
                return Err(StoreError::Corrupt);
            }
            current
                .apply(&record.change)
                .map_err(|_| StoreError::Corrupt)?;
            current.revision = record.revision;
            head = digest(&bytes);
        }
        Ok(current)
    }

    pub(crate) fn snapshot(&self) -> Result<Snapshot, StoreError> {
        self.unblocked()?;
        Ok(self.current.clone())
    }

    fn unblocked(&self) -> Result<(), StoreError> {
        self.blocked.map_or(Ok(()), Err)
    }

    pub(crate) fn update(&mut self, intent: UpdateIntent, at: u64) -> Result<Snapshot, StoreError> {
        self.unblocked()?;
        if intent.expected_revision != self.current.revision {
            return Err(StoreError::Conflict);
        }
        let change = match intent.action {
            Action::Create { plan } => Change::Create {
                id: new_id()?,
                plan,
                at,
            },
            action => Change::Update { action, at },
        };
        self.commit(change)?;
        self.snapshot()
    }

    pub(crate) fn tick(&mut self, through: u64) {
        if self.blocked.is_none() && valid_time(through) && self.current.has_due(through) {
            // A failed publication blocks future ticks. Startup replay resolves
            // whether the complete immutable record was actually published.
            let _ = self.commit(Change::Deliver { through });
        }
    }

    fn commit(&mut self, change: Change) -> Result<(), StoreError> {
        let mut next = self.current.clone();
        next.apply(&change)?;
        next.revision = next
            .revision
            .checked_add(1)
            .filter(|value| *value <= MAX_REVISION)
            .ok_or(StoreError::Capacity)?;
        let record = Record {
            version: VERSION,
            revision: next.revision,
            previous: self.head.clone(),
            change,
        };
        let mut journal = self.journal.clone();
        journal.tail.push(record);
        if journal.tail.len() >= self.rotation.0
            || serialise(&journal.tail)?.len() >= self.rotation.1
        {
            journal = Journal::at(next);
        }
        let result = (|| {
            let (latest, head) = Self::load_journal(&self.store)?.replay()?;
            if latest.revision != self.current.revision || head != self.head {
                return Err(StoreError::Conflict);
            }
            let (current, head) = journal.replay()?;
            self.store.publish_schedule_image(&serialise(&journal)?)?;
            Ok((current, head))
        })();
        match result {
            Ok((current, head)) => {
                self.journal = journal;
                self.current = current;
                self.head = head;
                Ok(())
            }
            Err(error) => {
                self.blocked = Some(error);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;
    const FIRST: u64 = NOW + 60;

    fn plan(repeat: Repeat) -> Plan {
        Plan {
            title: "Check the figures".into(),
            details: "Review the current figures.".into(),
            starts_at: FIRST,
            repeat,
        }
    }

    fn empty() -> Scheduler {
        Scheduler::restore(PrivateStore::memory(Domain::ScheduledTasks)).unwrap()
    }

    fn create(scheduler: &mut Scheduler, repeat: Repeat) -> String {
        let snapshot = update(scheduler, Action::Create { plan: plan(repeat) }, NOW).unwrap();
        snapshot.tasks.last().unwrap().id.clone()
    }

    fn update(scheduler: &mut Scheduler, action: Action, at: u64) -> Result<Snapshot, StoreError> {
        scheduler.update(
            UpdateIntent {
                expected_revision: scheduler.current.revision,
                action,
            },
            at,
        )
    }

    #[cfg(windows)]
    #[test]
    fn secondary_native_schedule_reopens_without_replaying_a_dismissed_reminder() {
        let base =
            std::env::temp_dir().join(format!("aster-schedule-fixture-{}", new_id().unwrap()));
        std::fs::create_dir(&base).unwrap();
        let id = "a".repeat(32);
        {
            let mut legacy = PrivateStore::open(&base, Domain::ScheduledTasks).unwrap();
            seed_legacy(&mut legacy, id.clone());
            assert!(matches!(Scheduler::open(&base), Err(StoreError::Conflict)));
        }
        {
            let mut scheduler = Scheduler::open(&base).unwrap();
            assert_eq!(scheduler.current.revision, 1);
            scheduler.rotation = (1, ROTATE_BYTES);
            scheduler.tick(FIRST + 3 * DAY);
            // Report a publish error rather than only a stale revision.
            let committed = scheduler
                .snapshot()
                .expect("first native encrypted image must publish");
            assert_eq!(committed.revision, 2);
            assert_eq!(scheduler.journal.checkpoint.revision, 2);
        }
        let journal = base
            .join("com.comzulca.aster-desktop-private-v1")
            .join("scheduled-tasks-v1");
        // A process can stop after creating the staged object but before replacing
        // the active image. Even a partial object must never replay as committed.
        {
            use crate::journal_privacy::{create_record_exact, OwnerSid};
            let owner = OwnerSid::current_process().unwrap();
            let staged =
                create_record_exact(&journal.join("schedule-stage-v2.dpapi"), &owner).unwrap();
            staged.sync_all().unwrap();
        }
        {
            let mut reopened = Scheduler::open(&base).unwrap();
            assert_eq!(reopened.current.tasks[0].id, id);
            assert!(matches!(
                reopened.update(
                    UpdateIntent {
                        expected_revision: 1,
                        action: Action::Remove { id: id.clone() }
                    },
                    FIRST + 3 * DAY
                ),
                Err(StoreError::Conflict)
            ));
            assert_eq!(reopened.current.tasks[0].unread_at, Some(FIRST + 3 * DAY));
            assert_eq!(reopened.current.tasks[0].next_at, Some(FIRST + 4 * DAY));
            update(
                &mut reopened,
                Action::Dismiss {
                    id: id.clone(),
                    due_at: FIRST + 3 * DAY,
                },
                FIRST + 3 * DAY,
            )
            .unwrap();
        }
        {
            let mut reopened = Scheduler::open(&base).unwrap();
            reopened.tick(FIRST + 3 * DAY);
            assert_eq!(reopened.current.revision, 3);
            assert_eq!(reopened.current.tasks[0].unread_at, None);
            let disk = std::fs::read(journal.join("schedule-active-v2.dpapi")).unwrap();
            let marker = b"Review the current figures.";
            assert!(!disk.windows(marker.len()).any(|part| part == marker));
            assert!(journal.join(format!("{}.dpapi", record_name(1))).exists());
            assert!(!journal.join("schedule-stage-v2.dpapi").exists());
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn once_delivers_only_at_due_and_dismissal_survives_restart() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Once);
        scheduler.tick(FIRST - 1);
        assert_eq!(scheduler.current.revision, 1);
        scheduler.tick(FIRST);
        scheduler.tick(FIRST + DAY);
        assert_eq!(scheduler.current.revision, 2);
        assert_eq!(scheduler.current.tasks[0].next_at, None);
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(FIRST));
        update(&mut scheduler, Action::Dismiss { id, due_at: FIRST }, FIRST).unwrap();
        let mut reopened = Scheduler::restore(scheduler.store).unwrap();
        reopened.tick(FIRST + DAY);
        assert_eq!(reopened.current.revision, 3);
        assert_eq!(reopened.current.tasks[0].unread_at, None);
    }

    #[test]
    fn daily_catch_up_coalesces_and_a_backwards_clock_does_not_replay() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Daily);
        let latest = FIRST + 8 * DAY;
        scheduler.tick(latest + 65);
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(latest));
        assert_eq!(scheduler.current.tasks[0].next_at, Some(latest + DAY));
        scheduler.tick(FIRST + 2 * DAY);
        assert_eq!(scheduler.current.revision, 2);
        assert!(matches!(
            update(
                &mut scheduler,
                Action::Dismiss { id, due_at: FIRST },
                latest + 70
            ),
            Err(StoreError::Conflict)
        ));
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(latest));
    }

    #[test]
    fn weekly_pause_skips_missed_occurrences_on_resume() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Weekly);
        update(
            &mut scheduler,
            Action::SetPaused {
                id: id.clone(),
                paused: true,
            },
            NOW,
        )
        .unwrap();
        scheduler.tick(FIRST + 14 * DAY);
        assert_eq!(scheduler.current.revision, 2);
        update(
            &mut scheduler,
            Action::SetPaused { id, paused: false },
            FIRST + 14 * DAY,
        )
        .unwrap();
        let next = FIRST + 21 * DAY;
        assert_eq!(scheduler.current.tasks[0].next_at, Some(next));
        assert_eq!(scheduler.current.tasks[0].unread_at, None);
        scheduler.tick(next);
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(next));
    }

    #[test]
    fn overdue_once_can_resume_then_replace_schedule_and_remove() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Once);
        update(
            &mut scheduler,
            Action::SetPaused {
                id: id.clone(),
                paused: true,
            },
            NOW,
        )
        .unwrap();
        scheduler.tick(FIRST + DAY);
        update(
            &mut scheduler,
            Action::SetPaused {
                id: id.clone(),
                paused: false,
            },
            FIRST + DAY,
        )
        .unwrap();
        scheduler.tick(FIRST + DAY);
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(FIRST));
        let new_time = FIRST + 2 * DAY;
        let edited = Plan {
            starts_at: new_time,
            ..plan(Repeat::Daily)
        };
        update(
            &mut scheduler,
            Action::Edit {
                id: id.clone(),
                plan: edited,
            },
            FIRST + DAY,
        )
        .unwrap();
        assert_eq!(scheduler.current.tasks[0].next_at, Some(new_time));
        assert_eq!(scheduler.current.tasks[0].unread_at, None);
        update(&mut scheduler, Action::Remove { id }, FIRST + DAY).unwrap();
        let reopened = Scheduler::restore(scheduler.store).unwrap();
        assert!(reopened.current.tasks.is_empty());
    }

    #[test]
    fn stale_revision_and_past_or_out_of_range_intents_leave_state_unchanged() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Daily);
        let stale = UpdateIntent {
            expected_revision: 0,
            action: Action::Remove { id },
        };
        assert!(matches!(
            scheduler.update(stale, NOW),
            Err(StoreError::Conflict)
        ));
        for starts_at in [NOW, FIRST + 1, MAX_TIME + 1] {
            let plan = Plan {
                starts_at,
                ..plan(Repeat::Once)
            };
            assert!(matches!(
                update(&mut scheduler, Action::Create { plan }, NOW),
                Err(StoreError::Denied)
            ));
        }
        assert_eq!(scheduler.current.revision, 1);
        assert_eq!(scheduler.current.tasks.len(), 1);
    }

    #[test]
    fn nested_payload_denies_unlisted_fields_and_operations() {
        let valid = json!({"expectedRevision":0,"action":{"kind":"create","plan":{
            "title":"Review","details":"","startsAt":FIRST,"repeat":"once"
        }}});
        assert!(serde_json::from_value::<UpdateIntent>(valid.clone()).is_ok());
        for path in ["/action/plan", "/action", ""] {
            let mut extra = valid.clone();
            extra.pointer_mut(path).unwrap()["execute"] = json!(true);
            assert!(serde_json::from_value::<UpdateIntent>(extra).is_err());
        }
        assert!(serde_json::from_value::<UpdateIntent>(json!({
            "expectedRevision":0,"action":{"kind":"deliver","through":FIRST}
        }))
        .is_err());
        assert!(serde_json::from_value::<UpdateIntent>(json!({
            "expectedRevision":0,"action":{"kind":"dismiss","id":"0".repeat(32),"dueAt":FIRST}
        }))
        .is_ok());
    }

    #[test]
    fn bounded_tasks_never_silently_evict_an_existing_plan() {
        let mut scheduler = empty();
        for _ in 0..MAX_TASKS {
            create(&mut scheduler, Repeat::Daily);
        }
        assert!(matches!(
            update(
                &mut scheduler,
                Action::Create {
                    plan: plan(Repeat::Once)
                },
                NOW
            ),
            Err(StoreError::Capacity)
        ));
        assert_eq!(scheduler.current.tasks.len(), MAX_TASKS);
        assert!(scheduler.snapshot().is_ok());
    }

    #[test]
    fn interrupted_delivery_blocks_this_instance_and_reopens_exactly_once() {
        for after_write in [false, true] {
            let mut scheduler = empty();
            create(&mut scheduler, Repeat::Once);
            scheduler.store.fail_next_append_for_test(after_write);
            scheduler.tick(FIRST);
            assert!(matches!(scheduler.snapshot(), Err(StoreError::Io)));
            scheduler.tick(FIRST + DAY);
            let mut reopened = Scheduler::restore(scheduler.store).unwrap();
            assert_eq!(reopened.current.revision, if after_write { 2 } else { 1 });
            reopened.tick(FIRST + DAY);
            assert_eq!(reopened.current.revision, 2);
            assert_eq!(reopened.current.tasks[0].unread_at, Some(FIRST));
        }
    }

    #[test]
    fn corrupt_chain_and_mismatched_record_name_are_rejected() {
        for (version, revision, previous) in [(2, 1, ""), (1, 2, ""), (1, 1, "mismatch")] {
            let mut store = PrivateStore::memory(Domain::ScheduledTasks);
            let record = Record {
                version,
                revision,
                previous: previous.into(),
                change: Change::Create {
                    id: "a".repeat(32),
                    plan: plan(Repeat::Once),
                    at: NOW,
                },
            };
            store
                .append(&record_name(1), &serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert!(matches!(
                Scheduler::restore(store),
                Err(StoreError::Corrupt)
            ));
        }
    }

    #[test]
    fn another_revision_rejects_cached_writes_and_preserves_delivery_on_reopen() {
        let mut scheduler = empty();
        let id = create(&mut scheduler, Repeat::Daily);
        let mut other = scheduler.journal.clone();
        other.tail.push(Record {
            version: VERSION,
            revision: 2,
            previous: scheduler.head.clone(),
            change: Change::Deliver { through: FIRST },
        });
        scheduler
            .store
            .publish_schedule_image(&serialise(&other).unwrap())
            .unwrap();
        assert!(matches!(
            update(&mut scheduler, Action::Remove { id }, FIRST),
            Err(StoreError::Conflict)
        ));
        assert!(matches!(scheduler.snapshot(), Err(StoreError::Conflict)));
        let mut reopened = Scheduler::restore(scheduler.store).unwrap();
        reopened.tick(FIRST);
        assert_eq!(reopened.current.revision, 2);
        assert_eq!(reopened.current.tasks[0].unread_at, Some(FIRST));
    }
    fn seed_legacy(store: &mut PrivateStore, id: String) {
        let entry = Record {
            version: VERSION,
            revision: 1,
            previous: String::new(),
            change: Change::Create {
                id,
                plan: plan(Repeat::Daily),
                at: NOW,
            },
        };
        store
            .append(&record_name(1), &serialise(&entry).unwrap())
            .unwrap();
    }

    #[test]
    fn migration_preserves_legacy_dismissal_and_survives_a_failed_first_publish() {
        let mut store = PrivateStore::memory(Domain::ScheduledTasks);
        let id = "a".repeat(32);
        seed_legacy(&mut store, id.clone());
        let mut previous = digest(&store.read(&record_name(1)).unwrap());
        for (revision, change) in [
            (2, Change::Deliver { through: FIRST }),
            (
                3,
                Change::Update {
                    action: Action::Dismiss {
                        id: id.clone(),
                        due_at: FIRST,
                    },
                    at: FIRST,
                },
            ),
        ] {
            let bytes = serialise(&Record {
                version: VERSION,
                revision,
                previous,
                change,
            })
            .unwrap();
            store.append(&record_name(revision), &bytes).unwrap();
            previous = digest(&bytes);
        }
        let mut scheduler = Scheduler::restore(store).unwrap();
        assert_eq!(scheduler.current.revision, 3);
        assert!(scheduler.store.schedule_image().unwrap().is_none());
        scheduler.store.fail_next_append_for_test(false);
        scheduler.tick(FIRST + DAY);
        assert!(scheduler.store.schedule_image().unwrap().is_none());
        let mut scheduler = Scheduler::restore(scheduler.store).unwrap();
        scheduler.tick(FIRST);
        assert_eq!(scheduler.current.tasks[0].unread_at, None);
        scheduler.tick(FIRST + DAY);
        assert_eq!(scheduler.current.revision, 4);
        assert_eq!(scheduler.current.tasks[0].id, id);
        assert_eq!(scheduler.current.tasks[0].unread_at, Some(FIRST + DAY));
        assert_eq!(scheduler.store.records().unwrap().len(), 3);
    }

    #[test]
    fn rotates_by_byte_budget_and_never_uses_a_corrupt_active_image_as_legacy() {
        let mut scheduler = empty();
        scheduler.rotation = (ROTATE_RECORDS, 220);
        create(&mut scheduler, Repeat::Daily);
        assert_eq!(scheduler.journal.checkpoint.revision, 1);
        assert!(scheduler.journal.tail.is_empty());
        let mut bad = scheduler.journal.clone();
        bad.checkpoint.tasks[0].next_at = Some(FIRST - DAY);
        scheduler
            .store
            .publish_schedule_image(&serialise(&bad).unwrap())
            .unwrap();
        assert!(matches!(
            Scheduler::restore(scheduler.store),
            Err(StoreError::Corrupt)
        ));
    }

    #[test]
    fn three_years_of_daily_tasks_rotate_without_replaying_dismissed_occurrences() {
        let mut scheduler = empty();
        scheduler.rotation = (10, ROTATE_BYTES);
        let ids = (0..MAX_TASKS)
            .map(|_| create(&mut scheduler, Repeat::Daily))
            .collect::<Vec<_>>();
        for day in 0..(3 * 365) {
            let time = FIRST + day * DAY;
            scheduler.tick(time);
            assert!(scheduler
                .current
                .tasks
                .iter()
                .all(|task| task.unread_at == Some(time) && task.next_at == Some(time + DAY)));
            for index in 0..3 {
                let id = ids[(day as usize * 3 + index) % MAX_TASKS].clone();
                update(&mut scheduler, Action::Dismiss { id, due_at: time }, time).unwrap();
            }
            if day % 30 == 0 || day == 3 * 365 - 1 {
                let revision = scheduler.current.revision;
                scheduler = Scheduler::restore(scheduler.store).unwrap();
                scheduler.rotation = (10, ROTATE_BYTES);
                scheduler.tick(time);
                assert_eq!(scheduler.current.revision, revision);
                assert_eq!(
                    scheduler
                        .current
                        .tasks
                        .iter()
                        .filter(|task| task.unread_at.is_none())
                        .count(),
                    3
                );
            }
        }
        assert!(scheduler.current.revision > 4096);
        assert!(scheduler.journal.tail.len() < 10);
        assert!(scheduler.store.records().unwrap().is_empty());
    }
}
