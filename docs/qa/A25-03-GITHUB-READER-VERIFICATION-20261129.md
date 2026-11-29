# A25-03 — GitHub reader receipt binding

The audit record is [Residual behaviour, 29 November](RESIDUAL-BEHAVIOR-20261129.md). Baseline: `ed12bc7dc3366aad7b89bf537eeb573f24258c14`, tree `d571bea9e4d40cc19c043baba59874cefea01e46`. The scope is the existing renderer's read-result presentation, not GitHub App authentication, OAuth, permission changes, disclosure, storage, write access, or native command semantics.

## Trace and acceptance

| Trace | Requirement and boundary | Candidate verification |
| --- | --- | --- |
| A25-03 / T-090, T-091, T-096 / SEC-02, SEC-08 | Preserve an explicit read request and bind the displayed receipt to the verified bridge, account/repository snapshot and exact path/branch. Do not carry old content into a new request or adopt a delayed receipt after closing or replacing the reader context. The Rust host's trusted-window, native guard, repository revalidation, operation timeout and epoch checks in `src-tauri/src/github_host.rs` are unchanged. | Mocked tests cover path-only, branch-only and combined edits; return to an old query without replay; successful new explicit read; mismatched receipt; repository selection; changed bridge with equal selectors; and late reply after close or context replacement. |
| A25-03 / SEC-06 | Present receipt path, branch and blob SHA separately from editable request controls. Render returned content as text, never initiate another read or a Meta request on edit, and preserve keyboard operation and status announcement. | Synthetic tests verify distinct contents and labels, inert source-looking text, unchanged read and Meta call counts on edit, focus movement with Tab and a new read on Enter. |

The content is visible only while its verified connection and query are current. Any field edit invalidates the displayed receipt and indicates that the user must read the file again. A result can only return after a new explicit request; changing back to an earlier field value does not restore it.

## Recorded evidence

- **Baseline FAIL**, 19:29 UTC: Linux x86-64, Node 24.22.3, Vitest 5.1.1. With the initial new tests but unchanged baseline renderer, `vitest run src/github-ui.test.tsx --reporter=dot` recorded 6 expected failures and 16 passing cases. Path/branch edit cases retained previous text; the initial baseline also lacked verified labels and retained old content on a bridge replacement.
- **Candidate PASS**, 19:30 UTC: same environment, candidate changes in `src/GitHubAccount.tsx` and `src/github-ui.test.tsx`. `tsc --noEmit`, `vitest run --reporter=dot` (248 tests across 19 files), `vite build` and `git diff --check` passed.
- **NOT RUN:** installed Windows UI/screen-reader check, real Aster GitHub App connection or live repository read, hosted Windows/installer checks for this local candidate. Mocked or local results are not installed, provider, package or release evidence.
