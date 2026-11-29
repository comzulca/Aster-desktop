# Windows engineering security remediation

## Baseline

The audit identified executable SHA-256 `9f4b3333392279c7b29fb2079e444ed23e5e1ff90e6f289ec861fa8729b97a63` (89,778,055 bytes, unsigned). The [installer job for PR #102](https://github.com/comzulca/Aster-desktop/actions/runs/46170889920/job/141062843318) reports all three identifiers for its test merge `61d496229c85d9f6cc556ecdcb74500f5c2661d4`. The merged baseline `ecccc3356a6ecef380fcb3008789520620211ae0` has no file differences from that test merge, but its independently produced installer has a different hash. The downloaded ZIP and executable were independently hashed and matched the GitHub receipt. No beta installation, owner data, keys, network inference or deletion are needed for the source checks.

## Vault form metadata

The native settings interface for the main WebView must successfully disable general autofill and read back false. Unknown, unavailable and failed settings leave vault access disabled; revocation does not require the privacy grant. The form and all four relevant fields independently opt out of HTML autocomplete. No browser-profile data is deleted, and the existing renderer lifecycle drops vault-scoped form and lookup state on successful disconnect/switch or unmount. A cancelled draft may be edited in the same granted session, never transferred to another one. The Rust native-operation gate still serializes effects; the host clears pending proposals on grant revocation and retains create-only, non-overwrite authority. There is no new note/folder deletion or filesystem IPC.

Source verification: renderer regression tests cover the privacy-denied UI, cancellation, and cleared fields across replacement; a Windows synthetic fixture checks that replaced vaults reject the previous note proposal while preserving both folders. The latter needs a Windows execution result. The jsdom runner cannot observe native autofill UI.

Installed Windows qualification (not yet run on this repair): test clean profiles and a synthetic preseeded profile on supported Evergreen and the test-only Fixed Version configuration separately. Under vault A, enter approved, cancelled and duplicate-attempt titles. Switch to an empty vault B, focus the empty title field and type a harmless matching prefix. Repeat after full app restart. Record whether native verification permits the form and whether native suggestions appear. Independently verify original bytes, absence of the cancelled file, and an empty vault B. Preserve any unrelated browsing data; legacy autofill cleanup is out of scope.

## Authorization coverage

The shipped permissions contain no file or folder deletion command. Conversation soft removal and temporary attachment removal are independent of OS-level vault deletion. A bounded vault operation is not evidence of process-wide confinement. Treat untested policy and distribution cases as outstanding validation, not demonstrated bugs.
## Follow-up: native review deadline and distribution boundary

The 29 November handoff tested the earlier PR test merge
[`c536ba49`](https://github.com/comzulca/Aster-desktop/actions/runs/46200006487)
with installer SHA-256 `4d7d3427ad08ae9b4660f53990b6c3252cdb528686240c4be71d5dbd288bd84e`.
Its installed-app test on Windows 11 with Evergreen found no inherited title
suggestions on the tested profile, both on replacement and after restart.
The expired note was never written, but the notice wrongly asserted that the
workspace was unavailable. A profile positively seeded by the affected beta
was not tested. SmartScreen stopped unsigned setup before any prerequisite
check in both guest attempts; neither attempt qualifies NSIS exit 10 or 11.

| Control | Expected behavior and regression evidence |
| --- | --- |
| SEC-02 / SEC-10: revocation after a privacy denial | Keep edits and lookup closed, clear volatile form data and keep the host's disconnect path reachable even when status itself is denied. Renderer fixtures cover initial denial, denial with an existing grant and a failed disconnect. No profile data is cleared. |
| SEC-03 / SEC-08: owned expiry vs. refusal | Notes and topics give the native dialog the host's original monotonic deadline. An exact approval arriving too late cannot create anything. A mismatched binding and a changed grant still fail independently. A timeout uses a distinct, closed result; an explicit cancel stays a cancel. Native unit tests cover the deadline boundary and typed result, and the renderer fixtures verify that retry is manual. |
| SEC-11: preserve and retry | The host still consumes the note proposal before commit validation and checks the original deadline again before the first durable write. The Windows fixture checks absent note and folder targets after expiry, refusal of a consumed proposal and an exact successful fresh note. |

These changes qualify source and automated fixtures only when their own checks
pass. A source merge is not a signed package or installed qualification. Run
the expiry/cancel/fresh-confirm controls on the exact next installed candidate,
recording that the destination stays absent after expiry and that scoped lookup
still works. In disposable Windows snapshots, verify clean and positively
seeded synthetic profiles, supported machine-wide and same-user Evergreen,
missing/unusable runtime and preservation of an earlier install on rejection.
Start from a traceable package accepted under normal Windows policy; confirm
signature, timestamp and hash if signed. Record SmartScreen separately from
actual setup and do not bypass it. No provider calls, broader OS confinement
claim, prior-profile cleanup or OS deletion coverage is implied.
