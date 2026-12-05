//! Host-authored persistent display history, separated by provider/model. Stored display metadata
//! never grants disclosure, financial authority, approvals or active requests.
//! Removing visible history is a tombstone; encrypted recovery records remain.

use crate::attachments::{validate_metadata, AttachmentKind, AttachmentMetadata};
use crate::private_store::{new_id, Domain, PrivateStore, StoreError};
use crate::processed_history::{validate_binding, ProcessedBinding};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

const PROVIDER: &str = "meta_model_api";
const MODEL: &str = "muse-spark-1.3-contributor";
const LUNA_PROVIDER: &str = "openai_responses_api";
/// v3 snapshots are text-only, Luna-only, and record review provenance instead
/// of a caller's inherited classification. Older snapshots stay readable.
const LUNA_REVIEWED_HISTORY_VERSION: u32 = 3;
const MAX_CONVERSATIONS: usize = 128;
const MAX_TEXT: usize = 512 * 1024;
const MAX_ENTRIES: usize = 256;
const MAX_COMPLETE_TURNS: usize = 20;

#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EntryState {
    Completed,
    Failed,
    Cancelled,
    Truncated,
    Refused,
    Interrupted,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Entry {
    pub id: String,
    pub role: String,
    pub content: String,
    pub request_id: String,
    pub state: EntryState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub processed_attachments: Option<Vec<AttachmentMetadata>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Conversation {
    pub id: String,
    pub title: String,
    pub updated_at: u64,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConversationSummary {
    pub id: String,
    pub title: String,
    pub updated_at: u64,
    pub entry_count: usize,
}

pub(crate) struct EligiblePair {
    pub prompt: String,
    pub answer: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum TurnAdmission {
    Synthetic,
    PublicEligible,
    LunaReviewedText,
}

impl TurnAdmission {
    #[cfg(test)]
    fn historical(class: &str) -> Option<Self> {
        match class {
            "synthetic" => Some(Self::Synthetic),
            "public_eligible" => Some(Self::PublicEligible),
            _ => None,
        }
    }

    fn persisted_tag(self) -> &'static str {
        match self {
            Self::Synthetic => "synthetic",
            Self::PublicEligible => "public_eligible",
            Self::LunaReviewedText => "luna_reviewed_text",
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Turn {
    request_id: String,
    user_entry: String,
    assistant_entry: Option<String>,
    // Keep the serialized key for historical replay; the new value records
    // native review provenance, not a "public" or "synthetic" declaration.
    #[serde(rename = "dataClass")]
    admission: TurnAdmission,
    eligible: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    processed_bindings: Vec<ProcessedBinding>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredConversation {
    version: u32,
    provider: String,
    model: String,
    display: Conversation,
    turns: Vec<Turn>,
    pending_request: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Event {
    Snapshot { conversation: StoredConversation },
    Remove { id: String, updated_at: u64 },
    Invalidate { updated_at: u64 },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    version: u32,
    sequence: u64,
    previous_sha256: String,
    event: Event,
}

fn decode_record(bytes: &[u8]) -> Result<Record, StoreError> {
    // Typed serde rejects duplicates and unknown fields. Preserve v1's absent
    // attachment-field contract, including an explicitly injected null field.
    let record: Record = serde_json::from_slice(bytes).map_err(|_| StoreError::Corrupt)?;
    if record.version == LUNA_REVIEWED_HISTORY_VERSION
        && !matches!(&record.event, Event::Snapshot { .. })
    {
        return Err(StoreError::Corrupt);
    }
    if let Event::Snapshot { conversation } = &record.event {
        if conversation.version != record.version {
            return Err(StoreError::Corrupt);
        }
        if record.version == 1 {
            let value: serde_json::Value =
                serde_json::from_slice(bytes).map_err(|_| StoreError::Corrupt)?;
            let entries = value["event"]["conversation"]["display"]["entries"]
                .as_array()
                .ok_or(StoreError::Corrupt)?;
            if entries
                .iter()
                .any(|entry| entry.get("processedAttachments").is_some())
            {
                return Err(StoreError::Corrupt);
            }
            let turns = value["event"]["conversation"]["turns"]
                .as_array()
                .ok_or(StoreError::Corrupt)?;
            if turns
                .iter()
                .any(|turn| turn.get("processedBindings").is_some())
            {
                return Err(StoreError::Corrupt);
            }
        }
    }
    Ok(record)
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn valid_id(id: &str) -> bool {
    (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn luna_identity(conversation: &StoredConversation) -> bool {
    conversation.provider == LUNA_PROVIDER && conversation.model == crate::policy::DEFAULT_MODEL
}

fn can_use_luna_conversation(conversation: &StoredConversation) -> bool {
    luna_identity(conversation)
        && (conversation.version == LUNA_REVIEWED_HISTORY_VERSION || conversation.turns.is_empty())
}

fn title(prompt: &str) -> String {
    let text = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text
        .chars()
        .filter(|ch| !ch.is_control() && !risky_format_mark(*ch))
        .take(64)
        .collect();
    if text.is_empty() {
        "New conversation".to_owned()
    } else {
        text
    }
}

fn risky_format_mark(ch: char) -> bool {
    matches!(ch,
        '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{180e}' | '\u{2060}' | '\u{feff}'
        | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

fn text_bytes(conversation: &Conversation) -> Result<usize, StoreError> {
    conversation.entries.iter().try_fold(0usize, |sum, entry| {
        sum.checked_add(entry.content.len())
            .ok_or(StoreError::Capacity)
    })
}

fn index_validated_entries(
    conversation: &StoredConversation,
) -> Result<HashMap<&str, &Entry>, StoreError> {
    let display = &conversation.display;
    if !matches!(conversation.version, 1 | 2 | LUNA_REVIEWED_HISTORY_VERSION)
        || (conversation.version == LUNA_REVIEWED_HISTORY_VERSION
            && (!luna_identity(conversation) || conversation.turns.is_empty()))
        || !matches!(
            (conversation.provider.as_str(), conversation.model.as_str()),
            (PROVIDER, MODEL) | (LUNA_PROVIDER, crate::policy::DEFAULT_MODEL)
        )
        || !valid_id(&display.id)
        || display.title.is_empty()
        || display.title.chars().count() > 64
        || display.title.chars().any(char::is_control)
        || display.title.chars().any(risky_format_mark)
        || display.entries.len() > MAX_ENTRIES
        || text_bytes(display)? > MAX_TEXT
        || conversation.turns.len() > MAX_ENTRIES / 2
    {
        return Err(StoreError::Corrupt);
    }
    let mut entries = HashMap::with_capacity(display.entries.len());
    let mut attachment_ids = HashSet::new();
    let mut processed_total = 0usize;
    for entry in &display.entries {
        if (conversation.provider == LUNA_PROVIDER && entry.processed_attachments.is_some())
            || !valid_id(&entry.id)
            || !valid_id(&entry.request_id)
            || !matches!(entry.role.as_str(), "user" | "assistant")
            || entry.content.contains('\0')
            || entries.insert(entry.id.as_str(), entry).is_some()
        {
            return Err(StoreError::Corrupt);
        }
        if let Some(attachments) = &entry.processed_attachments {
            if conversation.version != 2
                || entry.role != "user"
                || attachments.is_empty()
                || attachments.len() > 4
            {
                return Err(StoreError::Corrupt);
            }
            let mut ids = HashSet::new();
            let mut pdf_pages = 0usize;
            for attachment in attachments {
                validate_metadata(attachment).map_err(|_| StoreError::Corrupt)?;
                if !ids.insert(&attachment.id) || !attachment_ids.insert(&attachment.id) {
                    return Err(StoreError::Corrupt);
                }
                processed_total = processed_total
                    .checked_add(attachment.processed_bytes)
                    .ok_or(StoreError::Capacity)?;
                if attachment.kind == AttachmentKind::Pdf {
                    pdf_pages += attachment.page_count;
                }
            }
            if pdf_pages > 20 || processed_total > 16 * 1024 * 1024 {
                return Err(StoreError::Corrupt);
            }
        }
    }
    let mut request_ids = HashSet::new();
    let mut claimed = HashSet::new();
    let mut eligible_count = 0usize;
    let mut pending_count = 0usize;
    for turn in &conversation.turns {
        if !valid_id(&turn.request_id)
            || ((conversation.version == LUNA_REVIEWED_HISTORY_VERSION)
                != (turn.admission == TurnAdmission::LunaReviewedText))
            || !request_ids.insert(turn.request_id.as_str())
            || !claimed.insert(turn.user_entry.as_str())
        {
            return Err(StoreError::Corrupt);
        }
        let user = entries
            .get(turn.user_entry.as_str())
            .ok_or(StoreError::Corrupt)?;
        if user.role != "user"
            || user.request_id != turn.request_id
            || user.content.trim().is_empty()
            || user.content.len() > 32 * 1024
        {
            return Err(StoreError::Corrupt);
        }
        let references = user.processed_attachments.as_deref().unwrap_or(&[]);
        if references.len() != turn.processed_bindings.len()
            || (conversation.version == 1 && !turn.processed_bindings.is_empty())
        {
            return Err(StoreError::Corrupt);
        }
        for (metadata, binding) in references.iter().zip(&turn.processed_bindings) {
            validate_binding(binding)?;
            if *metadata != binding.metadata {
                return Err(StoreError::Corrupt);
            }
        }
        match &turn.assistant_entry {
            Some(id) => {
                if !claimed.insert(id.as_str()) {
                    return Err(StoreError::Corrupt);
                }
                let answer = entries.get(id.as_str()).ok_or(StoreError::Corrupt)?;
                if answer.role != "assistant" || answer.request_id != turn.request_id {
                    return Err(StoreError::Corrupt);
                }
                if turn.eligible {
                    if user.state != EntryState::Completed
                        || answer.state != EntryState::Completed
                        || answer.content.trim().is_empty()
                    {
                        return Err(StoreError::Corrupt);
                    }
                    eligible_count += 1;
                }
            }
            None => {
                if turn.eligible {
                    return Err(StoreError::Corrupt);
                }
                if conversation.pending_request.as_deref() == Some(turn.request_id.as_str()) {
                    if user.state != EntryState::Completed {
                        return Err(StoreError::Corrupt);
                    }
                    pending_count += 1;
                } else if user.state != EntryState::Interrupted {
                    return Err(StoreError::Corrupt);
                }
            }
        }
    }
    if claimed.len() != display.entries.len()
        || eligible_count > MAX_COMPLETE_TURNS
        || pending_count != usize::from(conversation.pending_request.is_some())
        || conversation
            .pending_request
            .as_ref()
            .is_some_and(|id| !valid_id(id))
    {
        return Err(StoreError::Corrupt);
    }
    Ok(entries)
}

fn validate(conversation: &StoredConversation) -> Result<(), StoreError> {
    index_validated_entries(conversation).map(|_| ())
}

pub(crate) struct History {
    store: PrivateStore,
    conversations: BTreeMap<String, StoredConversation>,
    removed: HashSet<String>,
    sequence: u64,
    previous_sha256: String,
    // An immutable append can fail before or after durable visibility. Until
    // a fresh replay validates the actual records, cached state must not be
    // exposed as healthy or used to continue another request.
    fault: bool,
}

/// Host-only membership view from one verified history state. Unknown is not retired.
pub(crate) struct ProjectHistory<'a> {
    live: HashSet<&'a str>,
    retired: &'a HashSet<String>,
}

impl<'a> ProjectHistory<'a> {
    pub(crate) fn is_live(&self, id: &str) -> bool {
        self.live.contains(id)
    }

    pub(crate) fn is_retired(&self, id: &str) -> bool {
        !self.is_live(id) && self.retired.contains(id)
    }

    #[cfg(test)]
    pub(crate) fn fixture(
        live: impl IntoIterator<Item = &'a str>,
        retired: &'a HashSet<String>,
    ) -> Self {
        Self {
            live: live.into_iter().collect(),
            retired,
        }
    }
}

impl History {
    pub(crate) fn open(base: &Path) -> Result<Self, StoreError> {
        Self::restore(PrivateStore::open(base, Domain::History)?)
    }

    fn restore(store: PrivateStore) -> Result<Self, StoreError> {
        let mut records = Vec::new();
        for (_, bytes) in store.records()? {
            let record = decode_record(&bytes)?;
            records.push((record, bytes));
        }
        records.sort_by_key(|(record, _)| record.sequence);
        let mut history = Self {
            store,
            conversations: BTreeMap::new(),
            removed: HashSet::new(),
            sequence: 0,
            previous_sha256: String::new(),
            fault: false,
        };
        for (record, bytes) in records {
            if !matches!(record.version, 1 | 2 | LUNA_REVIEWED_HISTORY_VERSION)
                || record.sequence
                    != history
                        .sequence
                        .checked_add(1)
                        .ok_or(StoreError::Capacity)?
                || record.previous_sha256 != history.previous_sha256
            {
                return Err(StoreError::Corrupt);
            }
            history.apply(record.event)?;
            history.sequence = record.sequence;
            history.previous_sha256 = digest(&bytes);
        }
        let interrupted: Vec<_> = history
            .conversations
            .values()
            .filter(|conversation| conversation.pending_request.is_some())
            .cloned()
            .collect();
        for mut conversation in interrupted {
            let request = conversation
                .pending_request
                .take()
                .ok_or(StoreError::Corrupt)?;
            let turn = conversation
                .turns
                .iter()
                .find(|turn| turn.request_id == request)
                .ok_or(StoreError::Corrupt)?;
            let user = conversation
                .display
                .entries
                .iter_mut()
                .find(|entry| entry.id == turn.user_entry)
                .ok_or(StoreError::Corrupt)?;
            user.state = EntryState::Interrupted;
            // Preserve recorded time; an untrusted system-clock change cannot
            // revive request state. No active worker or approval is restored.
            history.persist(Event::Snapshot { conversation })?;
        }
        Ok(history)
    }

    fn apply(&mut self, event: Event) -> Result<(), StoreError> {
        match event {
            Event::Snapshot { conversation } => {
                validate(&conversation)?;
                if self.removed.contains(&conversation.display.id)
                    || self
                        .conversations
                        .get(&conversation.display.id)
                        .is_some_and(|previous| {
                            previous.provider != conversation.provider
                                || previous.model != conversation.model
                                || (previous.version == LUNA_REVIEWED_HISTORY_VERSION
                                    && conversation.version != LUNA_REVIEWED_HISTORY_VERSION)
                                || (previous.version != LUNA_REVIEWED_HISTORY_VERSION
                                    && conversation.version == LUNA_REVIEWED_HISTORY_VERSION
                                    && !previous.turns.is_empty())
                        })
                    || (!self.conversations.contains_key(&conversation.display.id)
                        && self.conversations.len() >= MAX_CONVERSATIONS)
                {
                    return Err(StoreError::Corrupt);
                }
                self.conversations
                    .insert(conversation.display.id.clone(), conversation);
            }
            Event::Remove { id, updated_at: _ } => {
                if !valid_id(&id)
                    || self.conversations.remove(&id).is_none()
                    || !self.removed.insert(id)
                {
                    return Err(StoreError::Corrupt);
                }
            }
            Event::Invalidate { updated_at: _ } => {
                for conversation in self.conversations.values_mut() {
                    if conversation.pending_request.is_some() {
                        return Err(StoreError::Corrupt);
                    }
                    for turn in &mut conversation.turns {
                        turn.eligible = false;
                    }
                }
            }
        }
        Ok(())
    }

    fn ensure_current(&self) -> Result<(), StoreError> {
        if self.fault {
            return Err(StoreError::Corrupt);
        }
        let mut records = Vec::new();
        for (_, bytes) in self.store.records()? {
            let record = decode_record(&bytes)?;
            records.push((record, bytes));
        }
        if u64::try_from(records.len()).map_err(|_| StoreError::Capacity)? != self.sequence {
            return Err(StoreError::Corrupt);
        }
        records.sort_by_key(|(record, _)| record.sequence);
        let mut previous = String::new();
        for (offset, (record, bytes)) in records.into_iter().enumerate() {
            if !matches!(record.version, 1 | 2 | LUNA_REVIEWED_HISTORY_VERSION)
                || record.sequence != u64::try_from(offset + 1).map_err(|_| StoreError::Capacity)?
                || record.previous_sha256 != previous
            {
                return Err(StoreError::Corrupt);
            }
            previous = digest(&bytes);
        }
        if previous != self.previous_sha256 {
            return Err(StoreError::Corrupt);
        }
        Ok(())
    }

    fn persist(&mut self, mut event: Event) -> Result<(), StoreError> {
        let record_version = if let Event::Snapshot { conversation } = &mut event {
            // Preserve v3 provenance on completion and interrupted recovery;
            // continue emitting v2 for legacy snapshots that need recovery.
            conversation.version = conversation.version.max(2);
            conversation.version
        } else {
            2
        };
        self.ensure_current()?;
        match &event {
            Event::Snapshot { conversation } => {
                validate(conversation)?;
                if self.removed.contains(&conversation.display.id) {
                    return Err(StoreError::Denied);
                }
                if !self.conversations.contains_key(&conversation.display.id)
                    && self.conversations.len() >= MAX_CONVERSATIONS
                {
                    return Err(StoreError::Capacity);
                }
            }
            Event::Remove { id, .. } => {
                if !self.conversations.contains_key(id) {
                    return Err(StoreError::Denied);
                }
            }
            Event::Invalidate { .. } => {
                if self
                    .conversations
                    .values()
                    .any(|conversation| conversation.pending_request.is_some())
                {
                    return Err(StoreError::Conflict);
                }
            }
        }
        let record = Record {
            version: record_version,
            sequence: self.sequence.checked_add(1).ok_or(StoreError::Capacity)?,
            previous_sha256: self.previous_sha256.clone(),
            event,
        };
        let bytes = serde_json::to_vec(&record).map_err(|_| StoreError::Corrupt)?;
        if let Err(error) = self.store.append(&new_id()?, &bytes) {
            self.fault = true;
            return Err(error);
        }
        let sequence = record.sequence;
        if let Err(error) = self.apply(record.event) {
            self.fault = true;
            return Err(error);
        }
        self.sequence = sequence;
        self.previous_sha256 = digest(&bytes);
        Ok(())
    }

    pub(crate) fn project_history(&self) -> Result<ProjectHistory<'_>, StoreError> {
        self.ensure_current()?;
        Ok(ProjectHistory {
            live: self.conversations.keys().map(String::as_str).collect(),
            retired: &self.removed,
        })
    }

    pub(crate) fn list(&self) -> Result<Vec<ConversationSummary>, StoreError> {
        self.ensure_current()?;
        let mut summaries: Vec<_> = self
            .conversations
            .values()
            .map(|conversation| {
                let display = &conversation.display;
                ConversationSummary {
                    id: display.id.clone(),
                    title: display.title.clone(),
                    updated_at: display.updated_at,
                    entry_count: display.entries.len(),
                }
            })
            .collect();
        summaries.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(summaries)
    }
    pub(crate) fn can_append_request(&self) -> Result<bool, StoreError> {
        self.ensure_current()?;
        // Space for two maximum JSON-escaped snapshots. No automatic eviction.
        self.store.has_capacity(Domain::History, 8 * 1024 * 1024, 2)
    }

    #[cfg(test)]
    pub(crate) fn create(&mut self, now: u64) -> Result<Conversation, StoreError> {
        self.create_for(now, PROVIDER, MODEL)
    }

    pub(crate) fn create_luna(&mut self, now: u64) -> Result<Conversation, StoreError> {
        self.create_for(now, LUNA_PROVIDER, crate::policy::DEFAULT_MODEL)
    }

    pub(crate) fn admit_luna(&self, id: &str) -> Result<bool, StoreError> {
        self.ensure_current()?;
        let c = self.conversations.get(id).ok_or(StoreError::Denied)?;
        Ok(can_use_luna_conversation(c))
    }

    fn create_for(
        &mut self,
        now: u64,
        provider: &str,
        model: &str,
    ) -> Result<Conversation, StoreError> {
        if self.conversations.len() >= MAX_CONVERSATIONS {
            return Err(StoreError::Capacity);
        }
        let display = Conversation {
            id: new_id()?,
            title: "New conversation".to_owned(),
            updated_at: now,
            entries: Vec::new(),
        };
        self.persist(Event::Snapshot {
            conversation: StoredConversation {
                version: 2,
                provider: provider.to_owned(),
                model: model.to_owned(),
                display: display.clone(),
                turns: Vec::new(),
                pending_request: None,
            },
        })?;
        Ok(display)
    }

    pub(crate) fn load(&self, id: &str) -> Result<Conversation, StoreError> {
        self.ensure_current()?;
        Ok(self
            .conversations
            .get(id)
            .ok_or(StoreError::Denied)?
            .display
            .clone())
    }

    pub(crate) fn remaining_text(&self, id: &str) -> Result<usize, StoreError> {
        self.ensure_current()?;
        let conversation = self.conversations.get(id).ok_or(StoreError::Denied)?;
        MAX_TEXT
            .checked_sub(text_bytes(&conversation.display)?)
            .ok_or(StoreError::Corrupt)
    }

    #[cfg(test)]
    pub(crate) fn begin_request(
        &mut self,
        id: &str,
        request_id: &str,
        prompt: &str,
        data_class: &str,
        now: u64,
    ) -> Result<Conversation, StoreError> {
        self.begin_request_with_attachments(id, request_id, prompt, data_class, now, Vec::new())
    }

    pub(crate) fn begin_luna_request(
        &mut self,
        id: &str,
        request_id: &str,
        prompt: &str,
        now: u64,
    ) -> Result<Conversation, StoreError> {
        self.begin_request_with_admission(
            id,
            request_id,
            prompt,
            TurnAdmission::LunaReviewedText,
            now,
            Vec::new(),
        )
    }

    #[cfg(test)]
    pub(crate) fn begin_request_with_attachments(
        &mut self,
        id: &str,
        request_id: &str,
        prompt: &str,
        data_class: &str,
        now: u64,
        processed_bindings: Vec<ProcessedBinding>,
    ) -> Result<Conversation, StoreError> {
        let admission = TurnAdmission::historical(data_class).ok_or(StoreError::Denied)?;
        self.begin_request_with_admission(
            id,
            request_id,
            prompt,
            admission,
            now,
            processed_bindings,
        )
    }

    #[allow(clippy::too_many_arguments)] // Bind reviewed processed references to the exact turn.
    fn begin_request_with_admission(
        &mut self,
        id: &str,
        request_id: &str,
        prompt: &str,
        admission: TurnAdmission,
        now: u64,
        processed_bindings: Vec<ProcessedBinding>,
    ) -> Result<Conversation, StoreError> {
        if !valid_id(request_id)
            || prompt.trim().is_empty()
            || prompt.len() > 32 * 1024
            || prompt.contains('\0')
        {
            return Err(StoreError::Denied);
        }
        let mut conversation = self
            .conversations
            .get(id)
            .ok_or(StoreError::Denied)?
            .clone();
        if admission == TurnAdmission::LunaReviewedText {
            if !can_use_luna_conversation(&conversation) || !processed_bindings.is_empty() {
                return Err(StoreError::Denied);
            }
            conversation.version = LUNA_REVIEWED_HISTORY_VERSION;
        } else if conversation.version == LUNA_REVIEWED_HISTORY_VERSION {
            return Err(StoreError::Denied);
        }
        if conversation.pending_request.is_some()
            || conversation
                .turns
                .iter()
                .any(|turn| turn.request_id == request_id)
        {
            return Err(StoreError::Conflict);
        }
        if conversation.display.entries.len() + 2 > MAX_ENTRIES
            || conversation
                .turns
                .iter()
                .filter(|turn| turn.eligible)
                .count()
                >= MAX_COMPLETE_TURNS
            || text_bytes(&conversation.display)?
                .checked_add(prompt.len())
                .is_none_or(|sum| sum > MAX_TEXT)
        {
            return Err(StoreError::Capacity);
        }
        if conversation.display.entries.is_empty() {
            conversation.display.title = title(prompt);
        }
        let entry_id = new_id()?;
        conversation.display.entries.push(Entry {
            id: entry_id.clone(),
            role: "user".to_owned(),
            content: prompt.to_owned(),
            request_id: request_id.to_owned(),
            state: EntryState::Completed,
            processed_attachments: if processed_bindings.is_empty() {
                None
            } else {
                Some(
                    processed_bindings
                        .iter()
                        .map(|b| b.metadata.clone())
                        .collect(),
                )
            },
        });
        conversation.turns.push(Turn {
            request_id: request_id.to_owned(),
            user_entry: entry_id,
            assistant_entry: None,
            admission,
            eligible: false,
            processed_bindings,
        });
        conversation.pending_request = Some(request_id.to_owned());
        conversation.display.updated_at = conversation.display.updated_at.max(now);
        let display = conversation.display.clone();
        self.persist(Event::Snapshot { conversation })?;
        Ok(display)
    }

    #[allow(clippy::too_many_arguments)] // Keep bound request and terminal eligibility explicit.
    pub(crate) fn finish_request(
        &mut self,
        id: &str,
        request_id: &str,
        answer: &str,
        state: EntryState,
        eligible: bool,
        now: u64,
    ) -> Result<Conversation, StoreError> {
        let mut conversation = self
            .conversations
            .get(id)
            .ok_or(StoreError::Denied)?
            .clone();
        if conversation.pending_request.as_deref() != Some(request_id) {
            return Err(StoreError::Conflict);
        }
        if answer.contains('\0')
            || text_bytes(&conversation.display)?
                .checked_add(answer.len())
                .is_none_or(|sum| sum > MAX_TEXT)
        {
            return Err(StoreError::Capacity);
        }
        if eligible && (state != EntryState::Completed || answer.trim().is_empty()) {
            return Err(StoreError::Denied);
        }
        let turn = conversation
            .turns
            .iter_mut()
            .find(|turn| turn.request_id == request_id)
            .ok_or(StoreError::Corrupt)?;
        let entry_id = new_id()?;
        turn.assistant_entry = Some(entry_id.clone());
        turn.eligible = eligible;
        conversation.display.entries.push(Entry {
            id: entry_id,
            role: "assistant".to_owned(),
            content: answer.to_owned(),
            request_id: request_id.to_owned(),
            state,
            processed_attachments: None,
        });
        conversation.pending_request = None;
        conversation.display.updated_at = conversation.display.updated_at.max(now);
        let display = conversation.display.clone();
        self.persist(Event::Snapshot { conversation })?;
        Ok(display)
    }

    pub(crate) fn luna_pairs(&self, id: &str) -> Result<Vec<EligiblePair>, StoreError> {
        if !self.admit_luna(id)? {
            return Err(StoreError::Denied);
        }
        self.eligible_pairs(id)
    }

    fn eligible_pairs(&self, id: &str) -> Result<Vec<EligiblePair>, StoreError> {
        self.ensure_current()?;
        let conversation = self.conversations.get(id).ok_or(StoreError::Denied)?;
        let entries = index_validated_entries(conversation)?;
        let mut pairs = Vec::new();
        for turn in conversation.turns.iter().filter(|turn| turn.eligible) {
            let prompt = entries
                .get(turn.user_entry.as_str())
                .ok_or(StoreError::Corrupt)?;
            let answer_id = turn.assistant_entry.as_deref().ok_or(StoreError::Corrupt)?;
            let answer = entries.get(answer_id).ok_or(StoreError::Corrupt)?;
            pairs.push(EligiblePair {
                prompt: prompt.content.clone(),
                answer: answer.content.clone(),
            });
        }
        Ok(pairs)
    }

    // This is deliberately a test-only bridge from real host-authored history
    // to the future text-only adapter. Never use legacy display DTOs, attachment
    // derivatives, stale revisions, or incomplete requests as a replay source.
    #[cfg(test)]
    fn snapshot_text_replay(
        &self,
        id: &str,
        credential_generation: u64,
    ) -> Result<([u8; 32], Vec<EligiblePair>), StoreError> {
        self.ensure_current()?;
        if credential_generation == 0 {
            return Err(StoreError::Denied);
        }
        let conversation = self.conversations.get(id).ok_or(StoreError::Denied)?;
        let entries = index_validated_entries(conversation)?;
        if conversation.pending_request.is_some() {
            return Err(StoreError::Conflict);
        }
        let mut hasher = Sha256::new();
        hasher.update(b"aster-host-text-replay-fixture-v1\0");
        hasher.update(id.as_bytes());
        hasher.update(self.sequence.to_be_bytes());
        hasher.update(credential_generation.to_be_bytes());
        let mut pairs = Vec::new();
        for turn in conversation.turns.iter().filter(|turn| turn.eligible) {
            let prompt = entries
                .get(turn.user_entry.as_str())
                .ok_or(StoreError::Corrupt)?;
            let ans_id = turn.assistant_entry.as_deref().ok_or(StoreError::Corrupt)?;
            let answer = entries.get(ans_id).ok_or(StoreError::Corrupt)?;
            if !turn.processed_bindings.is_empty() || prompt.processed_attachments.is_some() {
                return Err(StoreError::Denied);
            }
            for part in [
                turn.request_id.as_str(),
                turn.admission.persisted_tag(),
                &prompt.content,
                &answer.content,
            ] {
                hasher.update(Sha256::digest(part));
            }
            pairs.push(EligiblePair {
                prompt: prompt.content.clone(),
                answer: answer.content.clone(),
            });
        }
        Ok((hasher.finalize().into(), pairs))
    }

    /// Fixed host-owned local viewer uses the exact visible user entry. An
    /// orphan derived record or renderer-supplied metadata is never sufficient.
    pub(crate) fn processed_reference(
        &self,
        id: &str,
        request_id: &str,
        attachment_id: &str,
    ) -> Result<(ProcessedBinding, String), StoreError> {
        self.ensure_current()?;
        let conversation = self.conversations.get(id).ok_or(StoreError::Denied)?;
        validate(conversation)?;
        let turn = conversation
            .turns
            .iter()
            .find(|t| t.request_id == request_id)
            .ok_or(StoreError::Denied)?;
        let entry = conversation
            .display
            .entries
            .iter()
            .find(|e| e.id == turn.user_entry && e.role == "user" && e.request_id == request_id)
            .ok_or(StoreError::Corrupt)?;
        let metadata = entry
            .processed_attachments
            .as_ref()
            .and_then(|a| a.iter().find(|a| a.id == attachment_id))
            .ok_or(StoreError::Denied)?;
        let binding = turn
            .processed_bindings
            .iter()
            .find(|b| b.metadata == *metadata)
            .ok_or(StoreError::Corrupt)?;
        Ok((binding.clone(), turn.admission.persisted_tag().to_owned()))
    }

    pub(crate) fn invalidate_continuation(&mut self, now: u64) -> Result<(), StoreError> {
        self.persist(Event::Invalidate { updated_at: now })
    }

    /// Internal host call only AFTER separate native confirmation. This is a
    /// logical visibility tombstone, not secure erasure or quota reclamation.
    pub(crate) fn remove_after_native_confirmation(
        &mut self,
        id: &str,
        now: u64,
    ) -> Result<(), StoreError> {
        let conversation = self.conversations.get(id).ok_or(StoreError::Denied)?;
        if conversation.pending_request.is_some() {
            return Err(StoreError::Conflict);
        }
        self.persist(Event::Remove {
            id: id.to_owned(),
            updated_at: now,
        })
    }

    #[cfg(test)]
    pub(crate) fn memory() -> Self {
        Self::restore(PrivateStore::memory(Domain::History)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_meta_history_is_viewable_but_not_admitted_for_luna() {
        let mut history = History::memory();
        let legacy = history.create(1).unwrap();
        let modern = history.create_luna(2).unwrap();
        assert_eq!(history.load(&legacy.id).unwrap(), legacy);
        assert!(!history.admit_luna(&legacy.id).unwrap());
        assert!(history.admit_luna(&modern.id).unwrap());
        let restored = History::restore(history.store).unwrap();
        assert!(!restored.admit_luna(&legacy.id).unwrap());
        assert!(restored.admit_luna(&modern.id).unwrap());
    }

    #[test]
    fn classified_luna_history_stays_visible_but_new_text_has_distinct_provenance() {
        let mut history = History::memory();
        let legacy_luna = history.create_luna(1).unwrap().id;
        history
            .begin_request(
                &legacy_luna,
                "old-1",
                "Historical input",
                "public_eligible",
                2,
            )
            .unwrap();
        history
            .finish_request(
                &legacy_luna,
                "old-1",
                "Historical answer",
                EntryState::Completed,
                true,
                3,
            )
            .unwrap();
        let prior_display = history.load(&legacy_luna).unwrap();

        let legacy_meta = history.create(4).unwrap().id;
        let current = history.create_luna(4).unwrap().id;
        assert_eq!(
            history.begin_luna_request(&legacy_meta, "new-1", "New request", 5),
            Err(StoreError::Denied)
        );
        assert_eq!(
            history.begin_luna_request(&legacy_luna, "new-1", "New request", 5),
            Err(StoreError::Denied)
        );

        history
            .begin_luna_request(&current, "new-1", "My weekly planning outline", 5)
            .unwrap();
        history
            .finish_request(
                &current,
                "new-1",
                "One suggestion",
                EntryState::Completed,
                true,
                6,
            )
            .unwrap();
        history
            .begin_luna_request(&current, "new-2", "My next question", 7)
            .unwrap();
        let restored = History::restore(history.store).unwrap();

        assert_eq!(restored.load(&legacy_luna).unwrap(), prior_display);
        assert!(matches!(
            restored.luna_pairs(&legacy_luna),
            Err(StoreError::Denied)
        ));
        assert!(matches!(
            restored.luna_pairs(&legacy_meta),
            Err(StoreError::Denied)
        ));
        let pairs = restored.luna_pairs(&current).unwrap();
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].prompt, "My weekly planning outline");
        assert_eq!(pairs[0].answer, "One suggestion");
        let completed = &restored.conversations[&current];
        assert_eq!(completed.version, LUNA_REVIEWED_HISTORY_VERSION);
        assert!(completed
            .turns
            .iter()
            .all(|turn| turn.admission == TurnAdmission::LunaReviewedText));
        assert_eq!(
            completed.display.entries.last().unwrap().state,
            EntryState::Interrupted
        );
    }

    #[test]
    fn luna_review_provenance_cannot_be_mixed_with_legacy_classification() {
        let mut history = History::memory();
        let current = history.create_luna(1).unwrap().id;
        history
            .begin_luna_request(&current, "new-1", "My weekly planning outline", 2)
            .unwrap();
        let mut snapshot = history.conversations[&current].clone();
        snapshot.turns[0].admission = TurnAdmission::Synthetic;
        assert!(matches!(validate(&snapshot), Err(StoreError::Corrupt)));
        snapshot.turns[0].admission = TurnAdmission::LunaReviewedText;
        snapshot.version = 2;
        assert!(matches!(validate(&snapshot), Err(StoreError::Corrupt)));
        snapshot.version = LUNA_REVIEWED_HISTORY_VERSION;
        snapshot.provider = PROVIDER.into();
        snapshot.model = MODEL.into();
        assert!(matches!(validate(&snapshot), Err(StoreError::Corrupt)));
    }

    #[test]
    fn projects_membership_distinguishes_live_retired_unknown_and_unreadable() {
        let mut history = History::memory();
        let alive = history.create(1).unwrap().id;
        let retired = history.create(2).unwrap().id;
        history
            .remove_after_native_confirmation(&retired, 3)
            .unwrap();
        let view = history.project_history().unwrap();
        assert!(view.is_live(&alive));
        assert!(!view.is_retired(&alive));
        assert!(!view.is_live(&retired));
        assert!(view.is_retired(&retired));
        assert!(!view.is_live("unknown"));
        assert!(!view.is_retired("unknown"));
        history.fault = true;
        assert_eq!(history.project_history().err(), Some(StoreError::Corrupt));
    }

    #[test]
    fn text_replay_never_revives_invalidation_and_keeps_display() {
        let mut store = History::memory();
        let chat = store.create(10).unwrap().id;
        let request = new_id().unwrap();
        store
            .begin_request(&chat, &request, "first", "synthetic", 11)
            .unwrap();
        assert_eq!(
            store.snapshot_text_replay(&chat, 1).err(),
            Some(StoreError::Conflict)
        );
        let before = store
            .finish_request(&chat, &request, "answer", EntryState::Completed, true, 12)
            .unwrap();
        let (old, pairs) = store.snapshot_text_replay(&chat, 1).unwrap();
        assert_eq!(
            pairs.iter().map(|p| p.answer.as_str()).collect::<Vec<_>>(),
            ["answer"]
        );
        assert_ne!(old, store.snapshot_text_replay(&chat, 2).unwrap().0);
        assert_eq!(
            store.snapshot_text_replay(&chat, 0).err(),
            Some(StoreError::Denied)
        );
        store.invalidate_continuation(13).unwrap();
        let (new, pairs) = store.snapshot_text_replay(&chat, 2).unwrap();
        assert_ne!(old, new);
        assert!(pairs.is_empty());
        assert_eq!(store.load(&chat).unwrap(), before);
        store.remove_after_native_confirmation(&chat, 14).unwrap();
        assert_eq!(
            store.snapshot_text_replay(&chat, 2).err(),
            Some(StoreError::Denied)
        );
    }

    #[test]
    fn text_replay_rejects_approved_media_and_skips_failed_turns_without_deleting_them() {
        let mut store = History::memory();
        let chat = store.create(20).unwrap().id;
        let request = new_id().unwrap();
        store
            .begin_request(&chat, &request, "failed", "synthetic", 21)
            .unwrap();
        store
            .finish_request(&chat, &request, "partial", EntryState::Failed, false, 22)
            .unwrap();
        assert!(store.snapshot_text_replay(&chat, 1).unwrap().1.is_empty());
        let media = new_id().unwrap();
        store
            .begin_request_with_attachments(
                &chat,
                &media,
                "media",
                "synthetic",
                23,
                vec![processed_metadata()],
            )
            .unwrap();
        let display = store
            .finish_request(
                &chat,
                &media,
                "media derivative",
                EntryState::Completed,
                true,
                24,
            )
            .unwrap();
        assert_eq!(
            store.snapshot_text_replay(&chat, 1).err(),
            Some(StoreError::Denied)
        );
        assert_eq!(store.load(&chat).unwrap(), display);
        assert_eq!(display.entries.len(), 4);
    }

    fn processed_metadata() -> ProcessedBinding {
        ProcessedBinding {
            metadata: AttachmentMetadata {
                id: "1".repeat(32),
                kind: AttachmentKind::Pdf,
                label: "synthetic.pdf".into(),
                source_bytes: 128,
                processed_bytes: 128,
                page_count: 1,
            },
            source_sha256: "1".repeat(64),
            processed_sha256: "2".repeat(64),
        }
    }

    #[test]
    fn legacy_history_stays_readable_and_new_snapshots_are_version_two() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        let mut legacy: serde_json::Value =
            serde_json::from_slice(&history.store.records().unwrap()[0].1).unwrap();
        legacy["version"] = serde_json::json!(1);
        legacy["event"]["conversation"]["version"] = serde_json::json!(1);
        let original = serde_json::to_vec(&legacy).unwrap();
        let mut store = PrivateStore::memory(Domain::History);
        store.append(&new_id().unwrap(), &original).unwrap();
        let mut restored = History::restore(store).unwrap();
        assert_eq!(restored.load(&id).unwrap().entries.len(), 0);
        restored
            .begin_request(&id, "fresh", "Synthetic prompt", "synthetic", 2)
            .unwrap();
        let records = restored.store.records().unwrap();
        assert_eq!(records[0].1, original);
        let latest: serde_json::Value = serde_json::from_slice(&records[1].1).unwrap();
        assert_eq!(latest["version"], 2);
        assert_eq!(latest["event"]["conversation"]["version"], 2);
    }

    #[test]
    fn processed_reference_requires_exact_visible_turn_and_never_retains_original() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        let meta = processed_metadata();
        history
            .begin_request_with_attachments(
                &id,
                "request",
                "Synthetic native PDF; reattach for another native reading.",
                "synthetic",
                2,
                vec![meta.clone()],
            )
            .unwrap();
        assert_eq!(
            history
                .processed_reference(&id, "request", &meta.metadata.id)
                .unwrap()
                .0,
            meta
        );
        assert!(history
            .processed_reference(&id, "other", &meta.metadata.id)
            .is_err());
        assert!(history
            .processed_reference("other", "request", &meta.metadata.id)
            .is_err());
        history
            .finish_request(
                &id,
                "request",
                "Synthetic answer",
                EntryState::Completed,
                true,
                3,
            )
            .unwrap();
        let records = history.store.records().unwrap();
        let json = std::str::from_utf8(&records.last().unwrap().1).unwrap();
        assert!(!json.contains("originalPdf"));
        assert!(!json.contains("pngBase64"));
        assert!(!json.contains("sourcePath"));
        history.remove_after_native_confirmation(&id, 4).unwrap();
        assert!(history
            .processed_reference(&id, "request", &meta.metadata.id)
            .is_err());
    }

    #[test]
    fn duplicate_or_assistant_processed_references_deny() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        let meta = processed_metadata();
        assert!(history
            .begin_request_with_attachments(
                &id,
                "request",
                "Synthetic prompt",
                "synthetic",
                2,
                vec![meta.clone(), meta]
            )
            .is_err());
        assert!(history.load(&id).unwrap().entries.is_empty());
    }

    fn assert_fault_blocks_cached_history(history: &mut History, id: &str) {
        assert_eq!(history.list().unwrap_err(), StoreError::Corrupt);
        assert_eq!(history.load(id).unwrap_err(), StoreError::Corrupt);
        assert_eq!(history.remaining_text(id).unwrap_err(), StoreError::Corrupt);
        assert!(matches!(
            history.eligible_pairs(id),
            Err(StoreError::Corrupt)
        ));
        assert_eq!(
            history.can_append_request().unwrap_err(),
            StoreError::Corrupt
        );
        assert_eq!(history.create(4).unwrap_err(), StoreError::Corrupt);
    }

    #[test]
    fn failed_terminal_append_before_write_blocks_until_replay_marks_interrupted() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        history
            .begin_request(&id, "request", "Synthetic prompt", "synthetic", 2)
            .unwrap();
        let records_before = history.store.records().unwrap().len();
        history.store.fail_next_append_for_test(false);
        assert_eq!(
            history
                .finish_request(
                    &id,
                    "request",
                    "Synthetic answer",
                    EntryState::Completed,
                    true,
                    3,
                )
                .unwrap_err(),
            StoreError::Io
        );
        assert_eq!(history.store.records().unwrap().len(), records_before);
        assert_fault_blocks_cached_history(&mut history, &id);

        // A clean restart replays the unchanged pending intent, never the
        // failed cached completion. It appends only the interrupted state.
        let mut restored = History::restore(history.store).unwrap();
        let saved = restored.load(&id).unwrap();
        assert_eq!(saved.entries.len(), 1);
        assert_eq!(saved.entries[0].state, EntryState::Interrupted);
        assert!(restored.eligible_pairs(&id).unwrap().is_empty());
        assert_eq!(restored.store.records().unwrap().len(), records_before + 1);
        restored
            .begin_request(&id, "fresh", "Fresh synthetic prompt", "synthetic", 5)
            .unwrap();
    }

    #[test]
    fn unacknowledged_terminal_append_blocks_cache_but_replay_preserves_valid_record() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        history
            .begin_request(&id, "request", "Synthetic prompt", "synthetic", 2)
            .unwrap();
        let records_before = history.store.records().unwrap().len();
        history.store.fail_next_append_for_test(true);
        assert_eq!(
            history
                .finish_request(
                    &id,
                    "request",
                    "Synthetic answer",
                    EntryState::Completed,
                    true,
                    3,
                )
                .unwrap_err(),
            StoreError::Io
        );
        assert_eq!(history.store.records().unwrap().len(), records_before + 1);
        assert_fault_blocks_cached_history(&mut history, &id);

        // Validated immutable records, not an assumed refund or cached state,
        // decide recovery. Restoration still grants no active request/review.
        let mut restored = History::restore(history.store).unwrap();
        let saved = restored.load(&id).unwrap();
        assert_eq!(saved.entries.len(), 2);
        assert_eq!(saved.entries[1].state, EntryState::Completed);
        assert_eq!(restored.eligible_pairs(&id).unwrap().len(), 1);
        assert_eq!(restored.store.records().unwrap().len(), records_before + 1);
        restored
            .begin_request(&id, "fresh", "Fresh synthetic prompt", "synthetic", 5)
            .unwrap();
    }

    #[test]
    fn completed_pairs_restore_but_pending_requests_become_interrupted() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        history
            .begin_request(&id, "synthetic-1", "Synthetic first prompt", "synthetic", 2)
            .unwrap();
        history
            .finish_request(
                &id,
                "synthetic-1",
                "Synthetic answer",
                EntryState::Completed,
                true,
                3,
            )
            .unwrap();
        history
            .begin_request(
                &id,
                "synthetic-2",
                "Second synthetic prompt",
                "synthetic",
                4,
            )
            .unwrap();
        let mut restored = History::restore(history.store).unwrap();
        assert_eq!(
            restored.load(&id).unwrap().entries.last().unwrap().state,
            EntryState::Interrupted
        );
        assert_eq!(restored.eligible_pairs(&id).unwrap().len(), 1);
        assert!(restored
            .finish_request(&id, "synthetic-2", "", EntryState::Failed, false, 5)
            .is_err());
        restored
            .begin_request(
                &id,
                "synthetic-3",
                "Fresh synthetic request",
                "synthetic",
                6,
            )
            .unwrap();
    }

    #[test]
    fn partial_answers_never_continue_and_credential_change_invalidates_complete_pairs() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        for (number, state) in [
            EntryState::Cancelled,
            EntryState::Truncated,
            EntryState::Refused,
            EntryState::Failed,
        ]
        .into_iter()
        .enumerate()
        {
            let request = format!("request-{number}");
            history
                .begin_request(&id, &request, "Synthetic prompt", "synthetic", 2)
                .unwrap();
            assert!(history
                .finish_request(&id, &request, "Synthetic partial", state, true, 3)
                .is_err());
            history
                .finish_request(&id, &request, "Synthetic partial", state, false, 3)
                .unwrap();
        }
        assert!(history.eligible_pairs(&id).unwrap().is_empty());
        history
            .begin_request(&id, "complete", "Synthetic prompt", "synthetic", 4)
            .unwrap();
        history
            .finish_request(
                &id,
                "complete",
                "Synthetic answer",
                EntryState::Completed,
                true,
                5,
            )
            .unwrap();
        history.invalidate_continuation(6).unwrap();
        let restored = History::restore(history.store).unwrap();
        assert!(restored.eligible_pairs(&id).unwrap().is_empty());
        assert_eq!(restored.load(&id).unwrap().entries.len(), 10);
    }

    #[test]
    fn deletion_is_only_visible_history_and_preserves_encrypted_event_records() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        let count = history.store.records().unwrap().len();
        history.remove_after_native_confirmation(&id, 2).unwrap();
        assert_eq!(history.store.records().unwrap().len(), count + 1);
        assert!(history.load(&id).is_err());
        let restored = History::restore(history.store).unwrap();
        assert!(restored.list().unwrap().is_empty());
    }

    #[test]
    fn legacy_pairs_unknown_fields_and_broken_chains_deny_without_reset() {
        let mut history = History::memory();
        history.create(1).unwrap();
        let original = history.store.records().unwrap()[0].1.clone();
        for (path, value) in [
            ("model", serde_json::json!("retired-model")),
            ("provider", serde_json::json!("retired-provider")),
            ("approval", serde_json::json!(true)),
        ] {
            let mut data: serde_json::Value = serde_json::from_slice(&original).unwrap();
            data["event"]["conversation"][path] = value;
            let mut store = PrivateStore::memory(Domain::History);
            store
                .append(&new_id().unwrap(), &serde_json::to_vec(&data).unwrap())
                .unwrap();
            assert!(History::restore(store).is_err());
        }
        let mut data: serde_json::Value = serde_json::from_slice(&original).unwrap();
        data["previousSha256"] = serde_json::json!("not the genesis");
        let mut store = PrivateStore::memory(Domain::History);
        store
            .append(&new_id().unwrap(), &serde_json::to_vec(&data).unwrap())
            .unwrap();
        assert!(History::restore(store).is_err());
    }

    #[test]
    fn history_limits_deny_without_silent_truncation_or_eviction() {
        let mut history = History::memory();
        let id = history.create(1).unwrap().id;
        history
            .begin_request(&id, "request", "Synthetic prompt", "synthetic", 2)
            .unwrap();
        let too_large = "x".repeat(MAX_TEXT);
        assert_eq!(
            history
                .finish_request(&id, "request", &too_large, EntryState::Completed, true, 3)
                .unwrap_err(),
            StoreError::Capacity
        );
        assert_eq!(history.load(&id).unwrap().entries.len(), 1);
        history
            .finish_request(
                &id,
                "request",
                "Synthetic answer",
                EntryState::Completed,
                true,
                3,
            )
            .unwrap();
        assert!(history
            .begin_request(&id, "request", "Replayed", "synthetic", 4)
            .is_err());
        assert!(history
            .begin_request(&id, "unknown", "Synthetic prompt", "unknown", 4)
            .is_err());
    }
}
