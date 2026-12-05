//! Authentication proof belongs to the native host, not key syntax or React.
//! The protected record binds a successful fixed-model GET to the exact key.
//! It contains only a digest; no key, model response, URL override or authority.

use crate::private_store::{Domain, PrivateStore, StoreError};
use crate::provider::ProviderFailure;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ValidationState {
    Missing,
    Unverified,
    Valid,
    Invalid,
    Unavailable,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    sequence: u64,
    previous: String,
    fingerprint: Option<String>,
    state: ValidationState,
}

pub(crate) struct CredentialValidation {
    store: PrivateStore,
    sequence: u64,
    head: String,
    fingerprint: Option<String>,
    state: ValidationState,
    poisoned: bool,
    domain: Domain,
}

fn fingerprint(key: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"Aster/OpenAI/CredentialProof/v1\0");
    hash.update(crate::policy::DEFAULT_MODEL.as_bytes());
    hash.update(crate::policy::POLICY_VERSION.to_le_bytes());
    hash.update(b"\0");
    hash.update(key.as_bytes());
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl CredentialValidation {
    pub(crate) fn open(base: &Path) -> Result<Self, StoreError> {
        Self::restore_for_domain(
            PrivateStore::open(base, Domain::OpenAiCredentialProof)?,
            Domain::OpenAiCredentialProof,
        )
    }

    #[cfg(test)]
    fn restore(store: PrivateStore) -> Result<Self, StoreError> {
        Self::restore_for_domain(store, Domain::CredentialProof)
    }

    fn restore_for_domain(store: PrivateStore, domain: Domain) -> Result<Self, StoreError> {
        let (sequence, head, fingerprint, state) = Self::replay(&store)?;
        Ok(Self {
            store,
            sequence,
            head,
            fingerprint,
            state,
            poisoned: false,
            domain,
        })
    }

    fn replay(
        store: &PrivateStore,
    ) -> Result<(u64, String, Option<String>, ValidationState), StoreError> {
        let mut records = store.records()?;
        records.sort_by(|a, b| a.0.cmp(&b.0));
        let (mut sequence, mut head, mut saved_fingerprint, mut state) =
            (0u64, String::new(), None, ValidationState::Unverified);
        for (name, bytes) in records {
            let record: Record = serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
            let valid_identity = match (record.version, record.state, &record.fingerprint) {
                (1 | 2, ValidationState::Unverified, None) => true,
                (1 | 2, ValidationState::Valid | ValidationState::Invalid, Some(_)) => true,
                // Version 2 can suspend proof for an already acknowledged key.
                // Missing legacy identity and explicit tombstones stay unknown.
                (2, ValidationState::Unverified, Some(_)) => {
                    record.fingerprint == saved_fingerprint
                }
                _ => false,
            };
            if !valid_identity
                || record.sequence != sequence.checked_add(1).ok_or(StoreError::Corrupt)?
                || record.previous != head
                || name != format!("{:032x}", record.sequence)
                || record.fingerprint.as_ref().is_some_and(|hash| {
                    hash.len() != 64
                        || !hash
                            .bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
            {
                return Err(StoreError::Corrupt);
            }
            sequence = record.sequence;
            head = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            saved_fingerprint = record.fingerprint;
            state = record.state;
        }
        Ok((sequence, head, saved_fingerprint, state))
    }

    fn healthy(&self) -> bool {
        !self.poisoned
            && Self::replay(&self.store).is_ok_and(|(sequence, head, hash, state)| {
                sequence == self.sequence
                    && head == self.head
                    && hash == self.fingerprint
                    && state == self.state
            })
    }

    pub(crate) fn state(&self, key: Option<&str>) -> ValidationState {
        let Some(key) = key else {
            return ValidationState::Missing;
        };
        if !self.healthy() {
            return ValidationState::Unavailable;
        }
        if self
            .fingerprint
            .as_ref()
            .is_some_and(|hash| *hash == fingerprint(key))
        {
            self.state
        } else {
            ValidationState::Unverified
        }
    }

    pub(crate) fn require(&self, key: &str) -> Result<(), &'static str> {
        if self.state(Some(key)) == ValidationState::Valid {
            Ok(())
        } else {
            Err("credential_validation_required")
        }
    }

    fn append(
        &mut self,
        fingerprint: Option<String>,
        state: ValidationState,
    ) -> Result<(), StoreError> {
        if !self.healthy() {
            return Err(StoreError::Corrupt);
        }
        let sequence = self.sequence.checked_add(1).ok_or(StoreError::Capacity)?;
        let record = Record {
            version: 2,
            sequence,
            previous: self.head.clone(),
            fingerprint,
            state,
        };
        let bytes = serde_json::to_vec(&record).map_err(|_| StoreError::Corrupt)?;
        // Latch closed before a potentially uncertain durable append.
        self.poisoned = true;
        self.store.append(&format!("{sequence:032x}"), &bytes)?;
        self.sequence = sequence;
        self.head = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.fingerprint = record.fingerprint;
        self.state = state;
        self.poisoned = false;
        Ok(())
    }

    pub(crate) fn revoke(&mut self) -> Result<(), StoreError> {
        self.append(None, ValidationState::Unverified)
    }

    pub(crate) fn record_result(&mut self, key: &str, valid: bool) -> Result<(), StoreError> {
        self.append(
            Some(fingerprint(key)),
            if valid {
                ValidationState::Valid
            } else {
                ValidationState::Invalid
            },
        )
    }

    /// The caller revoked the previous proof before starting the GET. Only an
    /// exact-model success or an authentication rejection establishes key state.
    pub(crate) fn finish_verification(
        &mut self,
        sent_key: &str,
        current_key: Option<&str>,
        result: Result<(), ProviderFailure>,
    ) -> Result<ValidationState, &'static str> {
        if current_key != Some(sent_key) {
            // The host observed a removal or a different key while the GET ran.
            // A later return to the old key must pass identity review again.
            self.revoke().map_err(StoreError::code)?;
            return Err("credential_validation_stale");
        }
        match result {
            Ok(()) => {
                self.record_result(sent_key, true)
                    .map_err(StoreError::code)?;
                Ok(ValidationState::Valid)
            }
            Err(ProviderFailure::Authentication) => {
                self.record_result(sent_key, false)
                    .map_err(StoreError::code)?;
                Err(ProviderFailure::Authentication.code())
            }
            Err(failure) => Err(failure.code()),
        }
    }

    pub(crate) fn can_verify(&self) -> Result<bool, StoreError> {
        if !self.healthy() {
            return Err(StoreError::Corrupt);
        }
        // Two records for revocation/result and one reserved deletion tombstone.
        self.store.has_capacity(self.domain, 3 * 1024, 3)
    }

    pub(crate) fn begin_verification(&mut self, key: &str) -> Result<bool, &'static str> {
        if !self.can_verify().map_err(StoreError::code)? {
            return Err("credential_proof_capacity");
        }
        // An external Windows edit bypasses the configure dialog. An unknown
        // identity must not inherit contributor consent or prior continuation.
        let digest = fingerprint(key);
        let previous_identity_known = self.fingerprint.as_ref() == Some(&digest);
        self.append(
            previous_identity_known.then_some(digest),
            ValidationState::Unverified,
        )
        .map_err(StoreError::code)?;
        Ok(previous_identity_known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "LLM_0_SYNTHETIC_NOT_A_SECRET";
    fn empty() -> CredentialValidation {
        CredentialValidation::restore(PrivateStore::memory(Domain::CredentialProof)).unwrap()
    }

    fn legacy_valid_proof() -> CredentialValidation {
        let mut store = PrivateStore::memory(Domain::CredentialProof);
        let record = serde_json::json!({"version":1,"sequence":1,"previous":"","fingerprint":fingerprint(KEY),"state":"valid"});
        store
            .append(
                &format!("{:032x}", 1),
                &serde_json::to_vec(&record).unwrap(),
            )
            .unwrap();
        CredentialValidation::restore(store).unwrap()
    }
    fn readiness(validation: ValidationState) -> crate::LunaReadiness {
        crate::LunaReadiness {
            windows: true,
            live_build: true,
            stores_available: true,
            active: false,
            version_current: true,
            limit_reached: false,
            key_configured: true,
            validation,
            terms_accepted: true,
            requires_reconciliation: false,
            budget_configured: true,
        }
    }

    #[test]
    fn one_successful_metadata_verification_unlocks_ready_without_a_second_check() {
        let mut proof = empty();
        assert_eq!(
            readiness(proof.state(Some(KEY))).availability(|| true),
            "needs_credential"
        );
        // Simulate the native-reviewed exact-model metadata receipt offline.
        assert_eq!(proof.begin_verification(KEY), Ok(false));
        assert_eq!(
            proof.finish_verification(KEY, Some(KEY), Ok(())),
            Ok(ValidationState::Valid)
        );
        assert_eq!(proof.require(KEY), Ok(()));
        assert_eq!(
            readiness(proof.state(Some(KEY))).availability(|| true),
            "ready"
        );
        assert_eq!(
            readiness(proof.state(Some("different-offline-fixture"))).availability(|| true),
            "needs_credential"
        );
    }

    #[test]
    fn verified_key_never_overrides_luna_readiness_guards() {
        use crate::LunaReadiness;
        for (state, expected) in [
            (
                LunaReadiness {
                    windows: false,
                    ..readiness(ValidationState::Valid)
                },
                "unsupported",
            ),
            (
                LunaReadiness {
                    live_build: false,
                    ..readiness(ValidationState::Valid)
                },
                "qualification_required",
            ),
            (
                LunaReadiness {
                    stores_available: false,
                    ..readiness(ValidationState::Valid)
                },
                "attention_required",
            ),
            (
                LunaReadiness {
                    active: true,
                    ..readiness(ValidationState::Valid)
                },
                "busy",
            ),
            (
                LunaReadiness {
                    version_current: false,
                    ..readiness(ValidationState::Valid)
                },
                "version_expired",
            ),
            (
                LunaReadiness {
                    limit_reached: true,
                    ..readiness(ValidationState::Valid)
                },
                "budget_limit_reached",
            ),
            (
                LunaReadiness {
                    key_configured: false,
                    ..readiness(ValidationState::Valid)
                },
                "needs_credential",
            ),
            (
                LunaReadiness {
                    terms_accepted: false,
                    ..readiness(ValidationState::Valid)
                },
                "needs_terms",
            ),
            (
                LunaReadiness {
                    requires_reconciliation: true,
                    ..readiness(ValidationState::Valid)
                },
                "attention_required",
            ),
            (
                LunaReadiness {
                    budget_configured: false,
                    ..readiness(ValidationState::Valid)
                },
                "needs_budget",
            ),
        ] {
            assert_eq!(
                state.availability(|| panic!("No quote should be needed")),
                expected
            );
        }
        assert_eq!(
            readiness(ValidationState::Valid).availability(|| false),
            "attention_required"
        );
    }

    #[test]
    fn syntax_and_renderer_cannot_make_authentication_proof() {
        let proof = empty();
        assert_eq!(proof.state(None), ValidationState::Missing);
        assert_eq!(proof.state(Some(KEY)), ValidationState::Unverified);
        assert!(proof.require(KEY).is_err());
    }
    #[test]
    fn verification_reports_service_errors_without_authenticating_or_rejecting_the_key() {
        let mut proof = empty();
        proof.finish_verification(KEY, Some(KEY), Ok(())).unwrap();
        proof.revoke().unwrap();
        for failure in [
            ProviderFailure::Forbidden,
            ProviderFailure::ModelUnavailable,
            ProviderFailure::RateLimited,
            ProviderFailure::ProviderUnavailable,
            ProviderFailure::Network,
            ProviderFailure::Timeout,
            ProviderFailure::InvalidContract,
        ] {
            assert_eq!(
                proof.finish_verification(KEY, Some(KEY), Err(failure)),
                Err(failure.code())
            );
            assert_eq!(proof.state(Some(KEY)), ValidationState::Unverified);
        }
        assert_eq!(
            proof.finish_verification(KEY, Some(KEY), Err(ProviderFailure::Authentication)),
            Err("meta_authentication_failed")
        );
        assert_eq!(proof.state(Some(KEY)), ValidationState::Invalid);
    }
    #[test]
    fn a_changed_key_or_uncertain_write_cannot_return_an_authenticated_receipt() {
        let mut proof = empty();
        for result in [Ok(()), Err(ProviderFailure::Authentication)] {
            assert_eq!(
                proof.finish_verification(KEY, Some("different-synthetic-key"), result),
                Err("credential_validation_stale")
            );
            assert_eq!(proof.state(Some(KEY)), ValidationState::Unverified);
            assert!(proof.require("different-synthetic-key").is_err());
        }
        proof.store.fail_next_append_for_test(true);
        assert!(proof.finish_verification(KEY, Some(KEY), Ok(())).is_err());
        assert!(proof.require(KEY).is_err());
    }

    #[test]
    fn external_rotation_requires_new_identity_review_before_proof() {
        let mut proof = empty();
        assert_eq!(proof.begin_verification(KEY), Ok(false));
        proof.finish_verification(KEY, Some(KEY), Ok(())).unwrap();
        assert_eq!(proof.begin_verification(KEY), Ok(true));
        assert!(proof.require(KEY).is_err());
        proof.finish_verification(KEY, Some(KEY), Ok(())).unwrap();
        assert_eq!(proof.begin_verification("other-synthetic-key"), Ok(false));
        assert!(proof.require(KEY).is_err());
        assert!(proof.require("other-synthetic-key").is_err());
    }

    #[test]
    fn same_identity_survives_interruption_and_retry_without_authenticating() {
        let mut proof = legacy_valid_proof();
        assert_eq!(proof.require(KEY), Ok(()));
        assert_eq!(proof.begin_verification(KEY), Ok(true));
        let mut reopened = CredentialValidation::restore(proof.store).unwrap();
        assert!(reopened.require(KEY).is_err());
        assert_eq!(reopened.begin_verification(KEY), Ok(true));
        assert_eq!(
            reopened.finish_verification(KEY, Some(KEY), Err(ProviderFailure::Network)),
            Err(ProviderFailure::Network.code())
        );
        let mut retried = CredentialValidation::restore(reopened.store).unwrap();
        assert_eq!(retried.begin_verification(KEY), Ok(true));
        assert!(retried.require(KEY).is_err());
        retried.finish_verification(KEY, Some(KEY), Ok(())).unwrap();
        assert_eq!(retried.require(KEY), Ok(()));
    }

    #[test]
    fn a_different_identity_cannot_carry_old_context_through_interruption_or_stale_result() {
        let other = "other-synthetic-key";
        for changed_during_request in [false, true] {
            let mut proof = empty();
            proof.record_result(KEY, true).unwrap();
            if changed_during_request {
                assert_eq!(proof.begin_verification(KEY), Ok(true));
                assert_eq!(
                    proof.finish_verification(KEY, Some(other), Ok(())),
                    Err("credential_validation_stale")
                );
            } else {
                assert_eq!(proof.begin_verification(other), Ok(false));
            }
            let mut reopened = CredentialValidation::restore(proof.store).unwrap();
            assert!(reopened.require(KEY).is_err());
            assert!(reopened.require(other).is_err());
            assert_eq!(reopened.begin_verification(KEY), Ok(false));
        }
    }

    #[test]
    fn missing_legacy_identity_and_explicit_removal_cannot_inherit_old_grants() {
        let mut proof = legacy_valid_proof();
        let record = serde_json::json!({"version":1,"sequence":2,"previous":proof.head,"fingerprint":null,"state":"unverified"});
        proof
            .store
            .append(
                &format!("{:032x}", 2),
                &serde_json::to_vec(&record).unwrap(),
            )
            .unwrap();
        let mut reopened = CredentialValidation::restore(proof.store).unwrap();
        assert!(reopened.require(KEY).is_err());
        assert_eq!(reopened.begin_verification(KEY), Ok(false));
        reopened
            .finish_verification(KEY, Some(KEY), Ok(()))
            .unwrap();
        assert_eq!(reopened.begin_verification(KEY), Ok(true));
        assert_eq!(
            reopened.finish_verification(KEY, None, Ok(())),
            Err("credential_validation_stale")
        );
        let mut removed = CredentialValidation::restore(reopened.store).unwrap();
        assert_eq!(removed.begin_verification(KEY), Ok(false));
    }

    #[test]
    fn pending_proof_cannot_invent_an_identity_or_expand_the_legacy_format() {
        for (version, key) in [(1, KEY), (2, "unacknowledged-synthetic-key")] {
            let mut proof = legacy_valid_proof();
            let record = serde_json::json!({"version":version,"sequence":2,"previous":proof.head,"fingerprint":fingerprint(key),"state":"unverified"});
            proof
                .store
                .append(
                    &format!("{:032x}", 2),
                    &serde_json::to_vec(&record).unwrap(),
                )
                .unwrap();
            assert!(CredentialValidation::restore(proof.store).is_err());
        }
    }
    #[test]
    fn proof_is_exact_key_bound_and_replacement_deletion_revoke_it() {
        let mut proof = empty();
        proof.record_result(KEY, true).unwrap();
        assert_eq!(proof.require(KEY), Ok(()));
        assert_eq!(
            proof.state(Some("different-synthetic-key")),
            ValidationState::Unverified
        );
        proof.revoke().unwrap();
        assert!(proof.require(KEY).is_err());
        proof.record_result(KEY, false).unwrap();
        assert_eq!(proof.state(Some(KEY)), ValidationState::Invalid);
    }
    #[test]
    fn restored_proof_contains_no_key_and_restores_no_request_authority() {
        let mut proof = empty();
        proof.record_result(KEY, true).unwrap();
        let records = proof.store.records().unwrap();
        assert!(!String::from_utf8(records[0].1.clone())
            .unwrap()
            .contains(KEY));
        let restored = CredentialValidation::restore(proof.store).unwrap();
        assert_eq!(restored.require(KEY), Ok(()));
        assert!(restored.require("changed-key").is_err());
    }
    #[test]
    fn corrupt_or_non_contiguous_restore_fails_closed() {
        let mut store = PrivateStore::memory(Domain::CredentialProof);
        store.append(&format!("{:032x}", 2), br#"{"version":1,"sequence":2,"previous":"","fingerprint":null,"state":"unverified"}"#).unwrap();
        assert!(CredentialValidation::restore(store).is_err());
    }
    #[test]
    fn uncertain_revocation_never_keeps_a_live_valid_state() {
        for after_write in [false, true] {
            let mut proof = empty();
            proof.record_result(KEY, true).unwrap();
            proof.store.fail_next_append_for_test(after_write);
            assert!(proof.revoke().is_err());
            assert_eq!(proof.state(Some(KEY)), ValidationState::Unavailable);
            assert!(proof.require(KEY).is_err());
            // A committed tombstone is honoured after reopening; an append
            // that never happened is not falsely reported as durable deletion.
            if after_write {
                assert_eq!(
                    CredentialValidation::restore(proof.store)
                        .unwrap()
                        .state(Some(KEY)),
                    ValidationState::Unverified
                );
            }
        }
    }
    #[test]
    fn verification_reserves_room_for_revocation_result_and_deletion() {
        let mut proof = empty();
        for _ in 0..126 {
            proof.revoke().unwrap();
        }
        assert!(!proof.can_verify().unwrap());
        // The fixed record ceiling has not been raised; local deletion still
        // has room for a tombstone without a new validation network request.
        proof.revoke().unwrap();
        assert_eq!(proof.state(None), ValidationState::Missing);
        assert!(proof.require(KEY).is_err());
    }
    #[test]
    fn persisted_renderer_authority_or_invalid_state_shape_is_rejected() {
        for bytes in [
            br#"{"version":1,"sequence":1,"previous":"","fingerprint":null,"state":"valid"}"#.as_slice(),
            br#"{"version":1,"sequence":1,"previous":"","fingerprint":null,"state":"unavailable"}"#,
            br#"{"version":1,"sequence":1,"previous":"","fingerprint":null,"state":"unverified","confirmed":true}"#,
        ] {
            let mut store = PrivateStore::memory(Domain::CredentialProof);
            store.append(&format!("{:032x}", 1), bytes).unwrap();
            assert!(CredentialValidation::restore(store).is_err());
        }
    }
}
