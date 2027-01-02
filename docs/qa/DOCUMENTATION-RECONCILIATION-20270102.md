# Documentation reconciliation — 2 January 2027

## Scope and source baseline

Owner-authorised task: after integration of PR #159 only with all checks green, reconcile this repository's documentation and propose the corrections in an unmerged draft PR. Apply [SPEC-0006 NFR-012 / AC-085 / T-095](../specs/SPEC-0006.md#stable-requirements-and-verification-mapping), [AGENTS.md](../../AGENTS.md) and [Aster_security.md](../../Aster_security.md). Baseline: actual main `78c834d3c035656a31aaffaa44015d601089a497`, tree `2fc59b5ee14e0dd059391142ee02dded050af30e`, after squash integration of [PR #159](https://github.com/comzulca/Aster-desktop/pull/159). That tree equals the successful hosted test-merge checkout `716ec6037ab5ab19f4fb822af59194d73c446470` from [run 53187420783](https://github.com/comzulca/Aster-desktop/actions/runs/53187420783), attempt 1. This is not a new package qualification.

All first-party Markdown paths and inline relative references were inventoried, excluding vendored third-party and bundled instruction resources. Technical cross-review focuses on active entry points, build and setup guidance, current capability claims, provider contracts and the Alpha acceptance plan; frozen historical evidence is not reinterpreted as new acceptance. The previous [5 November reconciliation](DOCUMENTATION-RECONCILIATION-20261105.md) remains historical.

## Cross-review findings and corrections

| Finding | Primary source/evidence | Correction |
| --- | --- | --- |
| Current installation navigation pointed to the expired 10 December artifact. | Actual main and candidate run metadata and packaging logs; see [checkpoint](../ENGINEERING-STATUS.md#2-january-2027-source-and-installation-checkpoint). | Separate exact-main identity, completed earlier main build, test-merge candidate, retention, distinct ZIP/EXE digests and post-merge run status. Retain older receipts. |
| Current resolved versions were described by earlier maintenance prose. | [pnpm lock](../../pnpm-lock.yaml), [host Cargo lock](../../src-tauri/Cargo.lock), [workflow](../../.github/workflows/ci.yml), separate QA manifests. | Identify the exact resolved cohort and retained WinRT/vendor constraints, not an unverified “all latest” assertion. |
| Active and historical provider contracts were mixed. | [Host](../../src-tauri/src/lib.rs), [Luna](../../src-tauri/src/luna.rs), [policy](../../src-tauri/src/policy.rs), [admission](../../src-tauri/src/admission.rs). | Add current text contract and explicit legacy applicability; separate current limits from the earlier media transport. |
| Local reminders and Addons were not fully described in the active setup section. | [Scheduled Tasks UI](../../src/ScheduleTasks.tsx), [host reminders](../../src-tauri/src/scheduled_tasks.rs), [Addons UI](../../src/Customization.tsx), [profile flags](../../src-tauri/src/addon_profiles.rs), [GitHub host](../../src-tauri/src/github_host.rs). | Explain UTC reminders, explicit draft and local export review; keep isolated live previews and owner acceptance distinct. |
| Alpha plan linked to a missing security policy. | [Current security policy](../../Aster_security.md). | Correct the relative target without changing acceptance requirements. |

## Verification and limits

- Source archive integrity: all 512 tracked blobs and modes matched the GitHub base tree before changes. The candidate is limited to first-party Markdown; workflow, code, manifests, lockfiles, licensing inventory, bundled instructions, historical archive files and resources are unchanged.
- The original README disclaimer, image and caption are retained exactly. Provider history bodies remain intact, with dated applicability notes.
- Relative links: baseline 177 first-party Markdown files / 2,361 inline relative references / one missing path; candidate 179 files / 2,411 references / zero missing paths or heading-anchor findings. The local scanner excludes fenced code, vendored and bundled resources; it checks paths and GitHub-style heading anchors, not remote availability or every possible Markdown syntax.
- Local source-policy script replay: PASS, including probable-credential scan, reproducible inputs and JSON, vendored provenance, Tauri, WebView2 setup prerequisite, NSIS application identity, speech preparation, React runtime, reviewed WinRT ABI and CPU receipt verification (with their existing self-tests). This is a local script result, not the hosted job result.
- Exact manifest/lock comparison: PASS (12 direct frontend resolutions, 18 selected Rust resolutions and applicable entries in all three standalone QA fixture locks). Version/identity alignment, documentation-only scope, unchanged disclaimer and provider-history bodies, and staged whitespace check: PASS.
- No installer archive bytes were independently downloaded for this reconciliation. Values recorded in the checkpoint are the observed Actions metadata and packaging log, not passive package verification.
- Full frontend, Rust/Windows and packaged executable tests were not rerun locally for this documentation-only candidate. The new draft needs all five fresh hosted jobs before any integration. No new installation, physical-microphone, live provider/account, signing or production qualification; prior failures and residuals, including unresolved GLib, remain unchanged. Do not merge this draft as part of this task.
