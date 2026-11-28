# Windows engineering security remediation

## Baseline

The audit identified executable SHA-256 `9f4b3333392279c7b29fb2079e444ed23e5e1ff90e6f289ec861fa8729b97a63` (89,778,055 bytes, unsigned). The [installer job for PR #102](https://github.com/comzulca/Aster-desktop/actions/runs/46170889920/job/141062843318) reports all three identifiers for its test merge `61d496229c85d9f6cc556ecdcb74500f5c2661d4`. The merged baseline `ecccc3356a6ecef380fcb3008789520620211ae0` has no file differences from that test merge, but its independently produced installer has a different hash. The downloaded ZIP and executable were independently hashed and matched the GitHub receipt. No beta installation, owner data, keys, network inference or deletion are needed for the source checks.

## Vault form metadata

The native settings interface for the main WebView must successfully disable general autofill and read back false. Unknown, unavailable and failed settings leave vault access disabled; revocation does not require the privacy grant. The form and all four relevant fields independently opt out of HTML autocomplete. No browser-profile data is deleted, and the existing renderer lifecycle drops vault-scoped form and lookup state on successful disconnect/switch or unmount. A cancelled draft may be edited in the same granted session, never transferred to another one. The Rust native-operation gate still serializes effects; the host clears pending proposals on grant revocation and retains create-only, non-overwrite authority. There is no new note/folder deletion or filesystem IPC.

Source verification: renderer regression tests cover the privacy-denied UI, cancellation, and cleared fields across replacement; a Windows synthetic fixture checks that replaced vaults reject the previous note proposal while preserving both folders. The latter needs a Windows execution result. The jsdom runner cannot observe native autofill UI.

Installed Windows qualification (not yet run on this repair): test clean profiles and a synthetic preseeded profile on supported Evergreen and the test-only Fixed Version configuration separately. Under vault A, enter approved, cancelled and duplicate-attempt titles. Switch to an empty vault B, focus the empty title field and type a harmless matching prefix. Repeat after full app restart. Record whether native verification permits the form and whether native suggestions appear. Independently verify original bytes, absence of the cancelled file, and an empty vault B. Preserve any unrelated browsing data; legacy autofill cleanup is out of scope.

## Authorization coverage

The shipped permissions contain no file or folder deletion command. Conversation soft removal and temporary attachment removal are independent of OS-level vault deletion. A bounded vault operation is not evidence of process-wide confinement. Treat untested policy and distribution cases as outstanding validation, not demonstrated bugs.
