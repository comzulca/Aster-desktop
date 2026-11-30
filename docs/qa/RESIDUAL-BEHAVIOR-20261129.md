# Residual-behavior review — 29 November 2026

Scope: the default branch of [Aster-desktop](https://github.com/comzulca/Aster-desktop)
at [`03cb90db5729bccfcd7a2d2eff60e49a2bcdc2a9`](https://github.com/comzulca/Aster-desktop/commit/03cb90db5729bccfcd7a2d2eff60e49a2bcdc2a9).
The review checked renderer receipts, project metadata, local vault boundaries,
Windows setup claims and the operating guides. All new fixtures ran in a
temporary Linux checkout with synthetic data and no provider or live GitHub
account flow. The built-in App connection is separate from the repository
access used for the review. No installed or owner-profile verification is
implied, and this change does not modify runtime code.

## Confirmed findings

| ID | Finding | Observed evidence | Suggested engineering acceptance |
| --- | --- | --- | --- |
| A25-01 | History can show a false success if an unexpected host response has a truthy non-boolean removal result. | In a mocked-host fixture, a malformed receipt did not remove the synthetic record, but the renderer reported removal. This does not demonstrate that the native Windows command returns malformed receipts. | Require exactly the typed boolean receipt. Unknown outcomes must not be reported as success or trigger automatic retry. |
| A25-02 | History can show a false failure after the host has already removed the conversation from visible history. | The fake host returned a successful removal and the record was absent. Forcing the subsequent list refresh to fail yielded “The conversation was not removed.” | Treat confirmed removal and list/detail refresh as independent outcomes. Clear the affected selection and report a display refresh failure without asserting that the host rolled back. |
| A25-03 | The built-in GitHub reader can show the old file next to a newly typed path and branch. | A fixture read returned the expected README bytes; editing both request fields left the original blob and text visible with no path/branch label for that displayed result. There was only one read and no provider send. | Clear the previous result when the request fields change, or explicitly label it with the verified receipt path and branch. Keep file text inert and do not add automatic reads. |
| A25-04 | Project assignment capacity counts hidden assignments to conversations removed from visible history. | An isolated Rust fixture using the exact project module and the protected store's in-memory implementation filled 512 assignment slots. A visibility filter hid all existing links, but the next assignment returned `Capacity` without changing revision. Reading the host removal and listing paths verified that history removal does not update the assignment store. | Count only live assignments for the active limit, without changing immutable history or reviving old IDs. Verify restart, store compatibility, idempotency, and no reallocation of another project's assignment. |

Code references: [history receipt and refresh](../../src/App.tsx),
[built-in reader](../../src/GitHubAccount.tsx),
[project snapshots and quota](../../src-tauri/src/projects.rs),
[host history and Projects commands](../../src-tauri/src/lib.rs).
The three renderer expectations above failed on the audited revision.
The project quota characterization passed by observing the known denial.
The Rust fixture used synthetic IDs and summaries; the Windows encrypted store
and 512 interactive operations were not exercised.

## Evidence not transferred

[PR #103](https://github.com/comzulca/Aster-desktop/pull/103) merged the
WebView2 prerequisite, vault form-autofill and native-review fixes. The
[exact merged-source run](https://github.com/comzulca/Aster-desktop/actions/runs/46282390416)
passed all five jobs. The [vault and setup QA record](V0251-WINDOWS-SECURITY-REMEDIATION.md)
keeps the older installed-profile retest separate from the merged build.
An exact installer run under normal Windows protections, an older profile with
positively seeded vault suggestions, physical mic acceptance and live provider
acceptance were not run in this review. SmartScreen blocked a prior unsigned
candidate before its Setup code ran. This is not a claim of complete audit,
security certification or release readiness.


## Follow-up — 30 November 2026

This remains the record of the original findings. A25-01 and A25-02 were addressed in [PR #106](https://github.com/comzulca/Aster-desktop/pull/106), A25-03 in [PR #105](https://github.com/comzulca/Aster-desktop/pull/105), and A25-04 in [PR #107](https://github.com/comzulca/Aster-desktop/pull/107). [PR #108](https://github.com/comzulca/Aster-desktop/pull/108) added a read-only catalogue refresh and made the isolated Windows DPAPI fixture a CI gate. See the [v0.2.5.2 evidence](../ENGINEERING-STATUS.md#30-november-2026-v0252-engineering-build) for the exact build and the [installed validation checklist](V0252-WINDOWS-PERSISTENCE-ACCEPTANCE.md) for what is still pending.
