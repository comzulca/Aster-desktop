# Aster Desktop v0.2.5.2: Windows persistence acceptance

Method: [Aster_builder verification gates](../../src-tauri/resources/aster-builder/references/verification.md).
These are distinct checks. A hosted PASS is not an installed-app PASS, and an
unsigned engineering installer is not a stable release. Do not disable Windows
protection, edit protected storage, use real conversations or credentials, or
send requests to Meta for this acceptance.

## Hosted Windows source gate

The Windows host job runs the exact opt-in Rust protected-store fixture on
the hosted Windows principal, using Windows DPAPI in a fresh disposable
temporary directory. It builds a full synthetic v1 Projects journal,
retires a synthetic conversation, reopens the History domain, assigns a new
conversation into the verified retired slot, and reopens the mixed v1/v2
Projects journal. It checks the surviving assignment, closed old slot, and that the reopened
History list contains the retained conversation but not the retired one.
It does not open an app window or run an installer. The full-journal setup
intentionally uses synthetic IDs; building it is relatively slow because each
append validates the existing protected records. The fixture removes its own
temporary directory and does not seed an installed profile.

To repeat on an isolated Windows engineering runner with prepared build inputs,
use the exact test invocation (do not run a broad `--ignored` test selection):

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib projects::tests::native_projects_v1_and_v2_replay_in_an_isolated_windows_profile -- --ignored --exact --test-threads=1
```

Record the exact source revision, run/attempt, and case result. Hosted evidence
is the matching `projects-persistence-fixture.json` and log in the Windows host
job. The job must observe exactly one executed, passing case, not merely Cargo
exit code zero. No fixture directory or protected record is uploaded.

## Manual installed-app gate (separate from CI)

### Prerequisites

1. Obtain the intended Windows x64 engineering artifact. Verify the GitHub ZIP
   and the extracted executable's SHA-256 against their independent receipts.
   Record source SHA, workflow run/attempt, EXE SHA-256, UTC date, Windows version,
   and profile type. Keep pull-request candidate and actual-main provenance
   separate. Do not use a package that does not match its receipt. If Windows
   blocks the unsigned candidate, preserve the message and record **BLOCKED**.
2. Use a disposable Windows VM or test account with synthetic saved history
   prepared separately: two visibly distinct saved conversations such as
   `Synthetic retained` and `Synthetic retiring`. Keep the same Windows user
   and profile throughout the restart. A blank new profile without an approved
   synthetic seed cannot complete this gate: record **BLOCKED**, not PASS. Do not
   copy another user's protected files or invent a way to bypass a provider or
   credential gate. The hosted fixture does not provide an installed seed.
3. Launch the verified build, open **Settings → About**, and check the displayed
   version, source commit, and engineering classification against the verified
   artifact. A mismatch is **FAIL**; do not record persistence as verified against
   a different build.

### Scenarios

| Check | Actions | Expected evidence |
| --- | --- | --- |
| Projects restart | Create a local project named `Synthetic persistence`, open **Synthetic retained**, choose **Manage project assignment**, select the project and save. Select **Refresh Projects** and inspect the selected project. Quit Aster fully and start the same build under the same Windows account. | The pre-existing conversation remains assigned both after refresh and restart; the project filter shows the correct conversation. Read-only refresh does not create a second project or repeat a mutation. |
| Cancel retirement | Open **Synthetic retiring**, then **Settings → Local data → Remove this conversation from history…**. Cancel the native confirmation. | The same synthetic conversation is still visible. |
| Confirm and reopen | Use the same path again and confirm in the native review. Clear search/project filters, verify the conversation is absent, then quit and restart Aster under the same Windows account. | **Synthetic retiring** remains absent; **Synthetic retained** still opens and retains its project assignment. This is logical retirement, not secure erasure or reclaimed history storage. |
| Distinguish boundaries | If a separately approved disposable test snapshot or instrumented harness is available, exercise the full-assignment and full-journal notices independently. Otherwise record **NOT RUN** for this installed UI scenario. | The applicable notice distinguishes an unavailable assignment slot from a journal write limit and displays neither as a confirmed save. |

Do not create 512 live conversations to reach the full-catalogue branch:
History allows at most 128 live conversations. Use hosted exact-fixture evidence
for native full-journal replay; an installed capacity scenario requires a
separately approved synthetic snapshot or harness, not edited protected records.

Enter **PASS**, **FAIL**, **BLOCKED**, or **NOT RUN** for each manual scenario
and attach only synthetic screenshots or privacy-safe notes. Preserve failures
and blocked checks, including security warnings; do not mark acceptance PASS
based on the source tests or installer creation alone.


## Observed engineering baseline

[Main run 46346065903](https://github.com/comzulca/Aster-desktop/actions/runs/46346065903), attempt 1, executed and passed the isolated DPAPI fixture at `d8c05e333f3aecd0ee564a6aca78ddb44b42bb12`, including the History assertions. See the [source-bound Windows receipt](https://github.com/comzulca/Aster-desktop/actions/runs/46346065903/artifacts/15345210064) and the [verified installer checksums](../ENGINEERING-STATUS.md#30-november-2026-v0252-engineering-build). All manual installed-app scenarios above remain **NOT RUN** on this receipt.
