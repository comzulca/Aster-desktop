# A25-04 project-assignment capacity

Baseline: `ed12bc7dc3366aad7b89bf537eeb573f24258c14`; see
[A25-04 in the residual-behavior review](RESIDUAL-BEHAVIOR-20261129.md#confirmed-findings).
Method: the bundled [Aster_builder](../../src-tauri/resources/aster-builder/SKILL.md)
authority, persistence and verification references. This is a source candidate,
not an installed Windows or release result.

## Contract and threat-to-test trace

| Control | Required behavior | Acceptance |
| --- | --- | --- |
| SEC-02 / SEC-08 | Only a verified history tombstone, not a missing or failed history read and never a renderer value, can establish that an old assignment may stop using a physical slot. An assignment request still requires a live conversation and valid existing project. | Full catalogue of live links denies link 513. Unknown old IDs remain occupied. Failed history reads, retired requested IDs and stale revisions have no effect. |
| SEC-07 / SEC-11 | A new assignment may replace one confirmed retired link in a full catalogue in the same append. Keep the 512-link map, 1,024-event/4 MiB journal and 64-project bounds. No repair loops, separate compaction writes, or history mutation. | Use one append for an explicit new assignment. A full event journal is still refused separately. Read/reopen and a repeated no-op append nothing. Verify an append failure before and after durable visibility and a restart between retirement and assignment. |
| SEC-11 / SEC-13 | Replay immutable, hash-chained v1 events with their original semantics and introduce a bounded v2 record only for the combined operation. Refuse mismatched event/version, unrelated or nonexistent link, missing project, broken chain and malformed data. | Restore a v1-only journal and a mixed v1/v2 journal, verify byte-identical old records, and refuse invalid fixtures. No read or startup migration writes. |

## Persistence decision and downgrade boundary

The native operation lease still serializes mutations. The Projects commands
hold the history lock while using a host-only membership view, then acquire the
Projects lock. History verifies its journal before returning the view. Missing
history denies the Projects command; an unknown ID is not reclaimed. The
renderer submits its ordinary assignment intent and never supplies a tombstone.

The project journal keeps the same protected storage domain, format envelope,
64-project bound, 512 physical slots and 1,024-event / 4 MiB allowance. A v1
assign or create retains its original record and replay semantics. When an
explicit new assignment would fill an already full map, the host chooses the
first confirmed retired link in deterministic key order and appends exactly one
v2 event with both changes. Reopening, listing, and repeating an already
selected assignment write nothing. No history file or old project record is
modified. The authenticated Projects v2 record replays from its own journal and
does not use the current history view on replay. Shape validation checks the old
and new link and project against the known preceding state. The trusted commit
checked the tombstone; verifying historical cross-domain rollback is outside
the existing local-data threat model.

A pre-change app can still read a journal that has only v1 events. Once the
first combined v2 event exists, the old app refuses Projects rather than
silently misinterpreting or trimming the journal. Do not delete protected files
to downgrade; use a build that understands the v2 event. The normal code does
not create v2 events just by opening an existing profile.

## Installed-Windows acceptance

The ignored, synthetic protected-store fixture below deliberately generates
513+ protected events in a new disposable temporary directory. It is opt-in
because appending 512 encrypted links requires a quadratic number of protected
reads on Windows. It creates no renderer, real key, provider session, real
profile or network request.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib projects::tests::native_projects_v1_and_v2_replay_in_an_isolated_windows_profile -- --exact --ignored
```

Observe v1 replay, confirmed history retirement and restart, one combined
assignment, then reopening both protected domains. For release acceptance,
also use a disposable installed Windows profile and inspect the assignment
controls and distinct capacity messages. Linux memory or Windows-target type
checks are not substitutes for these executions.
