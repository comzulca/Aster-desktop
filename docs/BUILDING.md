# Source checks and Windows engineering builds

For the current v0.2.5.7 Alpha, use the [2 January source and installation checkpoint](ENGINEERING-STATUS.md#2-january-2027-source-and-installation-checkpoint). The source uses `0.2.5+7`; Windows reports `0.2.5.7`. The unsigned GPT-6 Luna engineering build is offline and does not enable real key entry. Each rebuild needs its own source, run and checksums.

For the historical 23 November v0.2.5 baseline, the [build and security review](qa/SECURITY-REVIEW-V025-20261123.md) records the source, run, installer hash and outstanding tests for `a8d6123`. The [2 December v0.2.5.2 engineering build record](ENGINEERING-STATUS.md#2-december-2026-v0252-engineering-build) retains IPC protocol 6 and financial policy 4. The package uses `0.2.5+2` metadata; the unsigned Windows artifact gate expects a four-part product version of `0.2.5.2`. Read [AGENTS.md](../AGENTS.md) and the [current status](ENGINEERING-STATUS.md) before changes. Resolve build inputs from the pinned declarations and frozen locks. The [docs-only rebuild](ENGINEERING-STATUS.md#2-december-2026-documentation-only-rebuild) has its own commit and digests; the runtime reference record is not a moving link to the newest Actions artifact.

## Preparing the v0.2.5 speech resources

Run `python scripts/prepare-speech.py` before building the native host or NSIS installer. This stages the pinned CPU decoder, model and licenses in `reports/speech`. On Windows, `python scripts/prepare-speech.py --test-dir reports/speech` checks the resource identities and transcribes a known public recording. The installer's CI repeats that probe on the extracted package. Supply a directory whose path contains no symlinks or Windows reparse points. Use a private build workspace under your control throughout verification and execution.

The release archive, model and licenses have separate upstream identities in [the preparation script](../scripts/prepare-speech.py). The pnpm and Cargo inventories cover their respective dependency graphs. CI also verifies and uploads `native-speech-inventory-<source>-<run>-<attempt>` for all nine speech resources extracted from the unsigned installer. It includes packaged path, upstream origin/revision, SHA-256, source revision and installer hash. This is provenance, not advisory coverage; review whisper.cpp and GGML advisories separately.

## Build cohort

| Input | Current declaration |
| --- | --- |
| Target | Windows x64 / MSVC; Windows 11 owner target, hosted Windows Server image for CI |
| Node | CI: `24.24.0` with bundled Undici `7.30.4`; supported local engine: `>=24.15.0 <25`. Use the CI pin for reproduction. |
| Package manager | Corepack / `pnpm@11.29.1` from [package.json](../package.json) |
| Rust | 1.97.0 with rustfmt and Clippy from [rust-toolchain.toml](../rust-toolchain.toml) |
| Native prerequisites | Microsoft C++ build tools and WebView2; Tauri requirements |
| Reproducible inputs | [pnpm-lock.yaml](../pnpm-lock.yaml), [Cargo.lock](../src-tauri/Cargo.lock), reviewed vendored sources and resource identities |

A Linux frontend build is not a Windows native/package result. Keep Windows, GPU and security settings unchanged. Do not use protection exclusions or a failed local compiler result as a reason to bypass a gate.

## Windows setup prerequisite

Aster's x64 NSIS package is a current-user installer that requires an existing,
working Microsoft Edge WebView2 **Evergreen x64 Runtime**. It neither downloads
nor redistributes a runtime, attempts an updater/elevation, nor accepts a Fixed
Version or preview-browser configuration as its setup prerequisite. Install or
repair the [official Evergreen runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download-section)
for the same Windows account first. In a disconnected Sandbox, stage the
Microsoft-signed Evergreen Standalone x64 package and verify it before running
it. If Microsoft installation fails, stop and retain its evidence; do not
weaken Windows protections. The process-scoped Fixed Version experiment in the
2026-11-28 QA report does not qualify an offline production package.

The prerequisite runs before maintenance can remove a previous installation
or install new files. Setup checks the Evergreen registration first. If
present, it runs a copy of the packaged Aster executable with a new
installer-owned temporary WebView profile. The probe creates and closes an
invisible controller without opening the Aster profile, loading its UI, or
calling any AI provider. Its 30-second in-process watchdog starts before
COM runtime setup; it does not bound NSIS extraction, launch or cleanup. It verifies the child process
uses a standard Evergreen installation path and checks that WebView2 exposes
and enforces the disabled autofill and password-autosave settings. It does not
bypass enterprise WebView2 profile overrides to qualify a different runtime.
Missing registration exits Setup with status 10. A prerequisite that cannot
be verified, including a failed probe launch or extraction, exits with status
11. The interactive message also reports the probe stage code when available.
Both exits also apply to silent setup; none produces a successful install,
launches Aster or removes an existing installation. This check is distinct
from normal Aster startup and does not assert that every later launch will
succeed. A SmartScreen block before Setup opens is not exit 10 or 11 and does
not qualify this prerequisite. See the [Windows security QA record](qa/V0251-WINDOWS-SECURITY-REMEDIATION.md#follow-up-native-review-deadline-and-distribution-boundary).

The [vendored NSIS template](../src-tauri/windows/installer.nsi) calls the
prerequisite in `.onInit`. Tauri's generic pre-install hook runs after an earlier
maintenance page that can remove an old installation. Aster also guards the
install and uninstall sections against directories belonging to Aster Desktop 2.
The reference is [Tauri CLI 2.13.1, source e8a79864](https://github.com/tauri-apps/tauri/blob/e8a798648533627cda58889c09ec970a47e56dc8/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi)
(Tauri Contributors, licensed under [Apache-2.0](../LICENSE) for this reuse).
Its original SHA-256 and the only permitted local delta are checked by
[`test_webview2_prerequisite.py`](../scripts/ci/test_webview2_prerequisite.py).
An upgrade of the Tauri CLI requires a reviewed rebase of that template.

## Frontend maintenance cohort

Use the declared Node and pnpm versions with the frozen [frontend lockfile](../pnpm-lock.yaml). It records the resolved Tauri API, Tauri CLI, Testing Library, jsdom, Vitest and Vite versions. At the 2 January source checkpoint, the resolved direct frontend cohort is:

| Package | Resolved version |
| --- | --- |
| Tauri API / CLI | 2.13.0 / 2.13.1 |
| React / React DOM | 19.3.1 / 19.3.1 |
| React / React DOM types | 19.3.4 / 19.3.0 |
| Testing Library React / user-event | 16.3.3 / 14.6.15 |
| jsdom / Vitest | 31.3.0 / 5.1.2 |
| Vite / TypeScript | 8.4.6 / 7.1.2 |

The frontend lockfile resolves Undici 8.14.1 separately from the copy bundled with Node (7.30.4). The application Cargo lock resolves Serde 1.0.230 and serde_json 1.0.158.

The Office host’s direct `windows-sys` dependency resolves to `0.101.0`. The reviewed WinRT group remains `windows`/`windows-core` `0.62.2` and `windows-future` `0.3.2`.

The application Cargo lock resolves cc 1.17.0, pin-project-lite 0.2.19, crc32fast 1.5.6, direct getrandom 0.4.4, serde_with 3.25.0 and serde_with_macros 3.25.0. The application and standalone scheduler fixture resolve `serde_json 1.0.158`; the fixture manifest pins that exact version. The application lock also resolves Tokio 1.55.1, reqwest 0.13.6, sha2 0.11.3, zune-core 0.5.6 and field-offset 0.3.8. The reviewed zune-jpeg 0.5.15 remains vendored. Standalone QA fixtures use their own manifests and lockfiles; the scheduler and codec fixtures must remain aligned with their applicable host dependencies. See [PR #159](https://github.com/comzulca/Aster-desktop/pull/159) for the candidate change and [current evidence](ENGINEERING-STATUS.md#2-january-2027-source-and-installation-checkpoint) for integration provenance. The [23 November review](ENGINEERING-STATUS.md#23-november-2026) records the transitive updates and retained constraints from that checkpoint. The [maintenance notes](RELEASE-NOTES-v0.2.4.md#dependency-maintenance--20-november-2026) link the candidate checks and main workflow. The [19 November review](qa/DEPENDENCY-REVIEW-20261119.md) explains the retained Windows ABI and vendored JPEG constraints.

## Source validation

In a dedicated checkout with the reviewed toolchain:

```powershell
corepack pnpm install --frozen-lockfile
corepack pnpm typecheck
corepack pnpm test
corepack pnpm build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo check --manifest-path src-tauri/Cargo.toml --locked --all-targets
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

The [source guard scripts](../scripts/ci) additionally check probable secrets, vendored provenance, Tauri/React/WinRT cohorts, speech path handling, failed speech resource publication and CPU receipts. [Run-LocalEngineeringChecks.ps1](../scripts/qa/Run-LocalEngineeringChecks.ps1) is an existing reviewed procedure; inspect its parameters and scope before use. Native/disposable credential fixtures need their specific authorised scope and must not touch a real owner key or production target.

## Mandatory hosted/package gates

The exact implementation is in [ci.yml](../.github/workflows/ci.yml). Preserve all five jobs: `source-policy`, `frontend`, `codec-source-fixtures`, `windows-host` and `engineering-installer`. A documentation change still needs its own current-source checks before normal integration; an earlier green run does not qualify changed source. The Windows job executes an isolated DPAPI Projects/history fixture and records a source-bound result. The packaging job verifies the build type and exact checkout commit embedded in the renderer and binds them to the installer manifest. Neither check replaces [installed Windows acceptance](qa/V0252-WINDOWS-PERSISTENCE-ACCEPTANCE.md).

The workflow generates target-filtered Cargo metadata, schema-2 third-party notices, licence inventories and frontend/Rust SBOM evidence before packaging. It requires the unchanged locked inputs, the original twelve resources plus the pinned speech assets, including their licenses, complete Windows Rust suite, strict Clippy and advisory checks. The default suite excludes two native Credential Manager cases; the workflow separately executes the exact two authorised disposable cases and records their scope.

After building the unsigned NSIS package, the actual release executable must pass all fifteen codec and six resource probes. Validate causal CPU evidence independently with [verify_cpu_receipt.py](../scripts/ci/verify_cpu_receipt.py). A diagnostic running after full-suite failure cannot turn the failed job into PASS. A compiled setup without the mandatory probes is not a qualified delivery.

## Stage without installing

Use the existing [passive verifier](../scripts/qa/Test-EngineeringInstallerArtifact.ps1) with independently observed expected ZIP SHA-256, source SHA, run and attempt. Default final staging requires actual-main `push`/`workflow_dispatch` provenance; a separately selected PR diagnostic must retain its candidate identity and must not become a final alias.

Cross-platform passive checks must distinguish Windows text checkout bytes from the ten immutable inert resources. The November installer contains the exact CRLF checkout representation of root LICENSE; no licence text or resource identity was changed. Do not claim a Linux static certificate-table check executed Windows Authenticode. The receipt records the native CI signature result separately from local static verification.

Do not launch the installer/application to verify an archive. Bind the manifest, supplemental evidence, all payload resources, notices, architecture, installer bytes/hash and signature status. An optional delivery alias must be proven byte-identical. Preserve `qualificationComplete=false`, owner-installed/live/signing/production gaps, historical failures and the unresolved GLib record. See the [delivered engineering receipt](qa/FINAL-ENGINEERING-V024-20261105.md) for an observed example.
