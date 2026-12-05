//! Native-confirmed, dated owner attestation; never proof of Meta entitlement.
use crate::{
    contributor_policy,
    private_store::{new_id, Domain, PrivateStore, StoreError},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

#[cfg(test)]
use crate::contributor_policy::TERMS_REVISION;
const OPENAI_HISTORICAL_TERMS_REVISION: &str = "openai-luna-std-2026-12-02";
pub(crate) const OPENAI_TERMS_REVISION: &str = "openai-luna-std-2026-12-05";
const OPENAI_HISTORICAL_TERMS_START: u64 = 1_796_169_600;
const OPENAI_TERMS_START: u64 = 1_796_428_800;

#[derive(Clone, Copy)]
enum ConsentProfile {
    OpenAiLuna,
    #[cfg(test)]
    LegacyMeta,
}

impl ConsentProfile {
    fn revision(self) -> &'static str {
        match self {
            Self::OpenAiLuna => OPENAI_TERMS_REVISION,
            #[cfg(test)]
            Self::LegacyMeta => TERMS_REVISION,
        }
    }

    fn accepts(self, revision: &str, version: u32, timestamp: u64, _accepted: bool) -> bool {
        match self {
            Self::OpenAiLuna => {
                version == 2
                    && match revision {
                        OPENAI_HISTORICAL_TERMS_REVISION => {
                            timestamp >= OPENAI_HISTORICAL_TERMS_START
                        }
                        OPENAI_TERMS_REVISION => timestamp >= OPENAI_TERMS_START,
                        _ => false,
                    }
            }
            #[cfg(test)]
            Self::LegacyMeta => {
                (version == 1
                    || (version == 2 && contributor_policy::record_version(timestamp) == 2))
                    && [TERMS_REVISION, contributor_policy::LEGACY_REVISION].contains(&revision)
                    && (!_accepted
                        || contributor_policy::accepted_record_valid(version, revision, timestamp))
            }
        }
    }

    fn current(self, time: u64) -> bool {
        self.accepts(
            self.revision(),
            contributor_policy::record_version(time),
            time,
            true,
        )
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContributorStatus {
    pub terms_revision: &'static str,
    pub accepted: bool,
    pub eligible: bool,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u32,
    sequence: u64,
    previous: String,
    revision: String,
    accepted: bool,
    timestamp: u64,
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub struct Contributor {
    store: PrivateStore,
    sequence: u64,
    head: String,
    accepted: bool,
    maximum_time: u64,
    fault: bool,
    profile: ConsentProfile,
}
impl Contributor {
    pub fn open(base: &Path) -> Result<Self, StoreError> {
        Self::restore_for_profile(
            PrivateStore::open(base, Domain::OpenAiTerms)?,
            ConsentProfile::OpenAiLuna,
        )
    }
    fn replay(
        store: &PrivateStore,
        profile: ConsentProfile,
    ) -> Result<(u64, String, bool, u64), StoreError> {
        let mut ordered = BTreeMap::new();
        for (_, bytes) in store.records()? {
            let r: Record = serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
            if ordered.insert(r.sequence, (r, bytes)).is_some() {
                return Err(StoreError::Corrupt);
            }
        }
        let (mut sequence, mut head, mut accepted, mut time) = (0, String::new(), false, 0);
        let mut seen_current_openai = false;
        for (_, (r, bytes)) in ordered {
            if !profile.accepts(&r.revision, r.version, r.timestamp, r.accepted)
                || r.sequence != sequence + 1
                || r.previous != head
                || r.timestamp < time
                || (seen_current_openai && r.revision == OPENAI_HISTORICAL_TERMS_REVISION)
            {
                return Err(StoreError::Corrupt);
            }
            seen_current_openai |= matches!(profile, ConsentProfile::OpenAiLuna)
                && r.revision == OPENAI_TERMS_REVISION;
            sequence += 1;
            head = hash(&bytes);
            accepted = r.accepted && r.revision == profile.revision();
            time = r.timestamp;
        }
        Ok((sequence, head, accepted, time))
    }
    #[cfg(test)]
    fn restore(store: PrivateStore) -> Result<Self, StoreError> {
        Self::restore_for_profile(store, ConsentProfile::LegacyMeta)
    }

    fn restore_for_profile(
        store: PrivateStore,
        profile: ConsentProfile,
    ) -> Result<Self, StoreError> {
        let (sequence, head, accepted, maximum_time) = Self::replay(&store, profile)?;
        Ok(Self {
            store,
            sequence,
            head,
            accepted,
            maximum_time,
            fault: false,
            profile,
        })
    }
    fn healthy(&self) -> bool {
        !self.fault
            && Self::replay(&self.store, self.profile)
                .is_ok_and(|(n, h, _, _)| n == self.sequence && h == self.head)
    }
    pub fn set(&mut self, accepted: bool, now: u64) -> Result<(), StoreError> {
        if !self.healthy()
            || now < self.maximum_time
            || (accepted && !self.profile.current(now))
            || (matches!(self.profile, ConsentProfile::OpenAiLuna) && !self.profile.current(now))
        {
            return Err(StoreError::Denied);
        }
        let r = Record {
            version: contributor_policy::record_version(now),
            sequence: self.sequence + 1,
            previous: self.head.clone(),
            revision: self.profile.revision().into(),
            accepted,
            timestamp: now,
        };
        let bytes = serde_json::to_vec(&r).map_err(|_| StoreError::Corrupt)?;
        if let Err(e) = self.store.append(&new_id()?, &bytes) {
            self.fault = true;
            return Err(e);
        }
        self.sequence += 1;
        self.head = hash(&bytes);
        self.accepted = accepted;
        self.maximum_time = now;
        Ok(())
    }
    pub fn status(&self, now: u64) -> ContributorStatus {
        let accepted = self.healthy()
            && self.accepted
            && now >= self.maximum_time
            && self.profile.current(now);
        ContributorStatus {
            terms_revision: self.profile.revision(),
            accepted,
            eligible: accepted,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terms_restore_and_revocation_never_grant_live_entitlement() {
        let now = contributor_policy::REVIEWED_AT + 100;
        let mut c = Contributor::restore(PrivateStore::memory(Domain::Terms)).unwrap();
        assert!(!c.status(now).accepted);
        c.set(true, now).unwrap();
        let mut c = Contributor::restore(c.store).unwrap();
        assert!(c.status(now).accepted);
        assert!(c.status(contributor_policy::EXPIRES_AT).accepted);
        assert!(!c.status(now - 1).accepted);
        c.set(false, now).unwrap();
        assert!(!c.status(now).accepted);
        c.set(true, contributor_policy::EXPIRES_AT).unwrap();
        let restored = Contributor::restore(c.store).unwrap();
        assert!(restored.status(contributor_policy::EXPIRES_AT).accepted);
    }
    #[test]
    fn legacy_acceptance_replays_without_reset_but_requires_fresh_review() {
        let mut store = PrivateStore::memory(Domain::Terms);
        let record = Record {
            version: 1,
            sequence: 1,
            previous: String::new(),
            revision: contributor_policy::LEGACY_REVISION.into(),
            accepted: true,
            timestamp: 1_790_978_400,
        };
        let bytes = serde_json::to_vec(&record).unwrap();
        store.append(&new_id().unwrap(), &bytes).unwrap();
        let mut c = Contributor::restore(store).unwrap();
        let now = contributor_policy::REVIEWED_AT;
        assert_eq!(c.sequence, 1);
        assert!(!c.status(now).accepted);
        c.set(true, now).unwrap();
        assert_eq!(c.sequence, 2);
        let mut restored = Contributor::restore(c.store).unwrap();
        assert!(restored.status(now).accepted);
        assert!(restored.set(true, now - 1).is_err());
        assert_eq!(restored.sequence, 2);
    }
    fn append_luna_record(
        store: &mut PrivateStore,
        sequence: u64,
        previous: String,
        revision: &str,
        accepted: bool,
        timestamp: u64,
    ) -> String {
        let record = Record {
            version: 2,
            sequence,
            previous,
            revision: revision.into(),
            accepted,
            timestamp,
        };
        let bytes = serde_json::to_vec(&record).unwrap();
        store.append(&new_id().unwrap(), &bytes).unwrap();
        hash(&bytes)
    }

    #[test]
    fn old_luna_acceptance_and_revocation_replay_but_cannot_authorize() {
        let mut store = PrivateStore::memory(Domain::OpenAiTerms);
        let head = append_luna_record(
            &mut store,
            1,
            String::new(),
            OPENAI_HISTORICAL_TERMS_REVISION,
            true,
            OPENAI_HISTORICAL_TERMS_START,
        );
        let old = Contributor::restore_for_profile(store, ConsentProfile::OpenAiLuna).unwrap();
        assert!(!old.status(OPENAI_TERMS_START).accepted);
        let mut store = old.store;
        // A previous build could still have appended old terms after the policy
        // date if this profile had not yet written any new-policy records.
        append_luna_record(
            &mut store,
            2,
            head,
            OPENAI_HISTORICAL_TERMS_REVISION,
            false,
            OPENAI_TERMS_START + 1,
        );
        let mut restored =
            Contributor::restore_for_profile(store, ConsentProfile::OpenAiLuna).unwrap();
        let now = OPENAI_TERMS_START + 2;
        assert_eq!(restored.sequence, 2);
        assert_eq!(restored.status(now).terms_revision, OPENAI_TERMS_REVISION);
        assert!(!restored.status(now).accepted);
        assert!(restored.set(true, OPENAI_TERMS_START).is_err());
        restored.set(true, now).unwrap();
        let mut restored =
            Contributor::restore_for_profile(restored.store, ConsentProfile::OpenAiLuna).unwrap();
        assert!(restored.status(now).accepted);
        restored.set(false, now + 1).unwrap();
        let restored =
            Contributor::restore_for_profile(restored.store, ConsentProfile::OpenAiLuna).unwrap();
        assert!(!restored.status(now + 1).accepted);
    }

    #[test]
    fn luna_terms_replay_rejects_unknown_revision_invalid_date_and_regression() {
        for (revision, timestamp) in [
            ("unexpected", OPENAI_TERMS_START),
            (OPENAI_TERMS_REVISION, OPENAI_TERMS_START - 1),
            (
                OPENAI_HISTORICAL_TERMS_REVISION,
                OPENAI_HISTORICAL_TERMS_START - 1,
            ),
        ] {
            let mut store = PrivateStore::memory(Domain::OpenAiTerms);
            append_luna_record(&mut store, 1, String::new(), revision, true, timestamp);
            assert!(Contributor::restore_for_profile(store, ConsentProfile::OpenAiLuna).is_err());
        }

        let mut store = PrivateStore::memory(Domain::OpenAiTerms);
        let head = append_luna_record(
            &mut store,
            1,
            String::new(),
            OPENAI_TERMS_REVISION,
            true,
            OPENAI_TERMS_START,
        );
        append_luna_record(
            &mut store,
            2,
            head,
            OPENAI_HISTORICAL_TERMS_REVISION,
            true,
            OPENAI_TERMS_START,
        );
        assert!(Contributor::restore_for_profile(store, ConsentProfile::OpenAiLuna).is_err());
    }
    #[test]
    fn unknown_revision_or_out_of_window_legacy_record_denies_replay() {
        for (revision, timestamp) in [
            ("unknown", contributor_policy::REVIEWED_AT),
            (
                contributor_policy::LEGACY_REVISION,
                contributor_policy::REVIEWED_AT,
            ),
        ] {
            let mut store = PrivateStore::memory(Domain::Terms);
            let record = Record {
                version: 1,
                sequence: 1,
                previous: String::new(),
                revision: revision.into(),
                accepted: true,
                timestamp,
            };
            store
                .append(&new_id().unwrap(), &serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert!(Contributor::restore(store).is_err());
        }
    }
}
