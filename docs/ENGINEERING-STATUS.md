# Current engineering status

## 2 January 2027: source and installation checkpoint

The latest integrated source at this review is [`78c834d3c035656a31aaffaa44015d601089a497`](https://github.com/comzulca/Aster-desktop/commit/78c834d3c035656a31aaffaa44015d601089a497), after squash integration of [PR #159](https://github.com/comzulca/Aster-desktop/pull/159). Package metadata remains `0.2.5+7`; Windows reports `0.2.5.7`. The PR workflow [53187420783](https://github.com/comzulca/Aster-desktop/actions/runs/53187420783), attempt 1, completed 1 January 2027 at 19:52:54 UTC with all five mandatory jobs successful. Its test-merge checkout `716ec6037ab5ab19f4fb822af59194d73c446470` and merged main have identical tree `2fc59b5ee14e0dd059391142ee02dded050af30e`, but different commit identities. The PR package is not an actual-main installer.

At this checkpoint the new [main push run 53283008437](https://github.com/comzulca/Aster-desktop/actions/runs/53283008437) was in progress. Do not claim that an installer from the merged revision has passed before its own completed run and source-bound receipt are available. The [last completed main build recorded below](#1-january-2027-earlier-main-build) is available for earlier-source offline QA, not validation of PR #159's dependency changes. GitHub Releases returned no published releases at the checkpoint; disabled startup discovery is not proof of release availability.

PR #159 updates direct and transitive dependency locks, including reqwest 0.13.6, serde_json 1.0.158, sha2 0.11.3, crc32fast 1.5.6, zune-core 0.5.6 and field-offset 0.3.8. The reviewed WinRT group (windows/windows-core 0.62.2 and windows-future 0.3.2) and vendored zune-jpeg 0.5.15 remain constrained. See the [build cohort](BUILDING.md#frontend-maintenance-cohort) for resolved pins and the [reconciliation record](qa/DOCUMENTATION-RECONCILIATION-20270102.md) for scope and verification.

### PR #159 candidate package evidence

| Item | Recorded value |
| --- | --- |
| Test-merge checkout | `716ec6037ab5ab19f4fb822af59194d73c446470` |
| ZIP | [Artifact 18421848949](https://github.com/comzulca/Aster-desktop/actions/runs/53187420783/artifacts/18421848949), 66,514,265 bytes, expires 2027-01-15T19:52:45Z |
| ZIP SHA-256 (Actions metadata) | `e2a054d8e201c0820b41863fd7573905bd07b771936b69da6a39c843f14dfd72` |
| EXE | `Aster Desktop_0.2.5+7_x64-setup.exe`, 89,803,260 bytes, Authenticode `NotSigned` |
| EXE SHA-256 ([packaging job](https://github.com/comzulca/Aster-desktop/actions/runs/53187420783/job/164711749321)) | `bc6a3a7054406e30fd58f221abc3c076a9b87c318a9f89edaebea7831ecddc0d` |

The hosted package job passed the fifteen codec and six resource probes, CPU receipt and packaged speech probe; qualification remains incomplete. These values were checked against hosted metadata and logs, not independently downloaded ZIP/EXE bytes. The default engineering build is offline only; the package is neither a stable release nor a signed or installed qualification.

## 1 January 2027: earlier main build

| Item | Recorded value |
| --- | --- |
| Checked-out main source | [`682bd4d39318c9e4bb8fb0b8924376485d595e30`](https://github.com/comzulca/Aster-desktop/commit/682bd4d39318c9e4bb8fb0b8924376485d595e30) |
| Hosted CI | [Run 53118491590](https://github.com/comzulca/Aster-desktop/actions/runs/53118491590), attempt 1, all five jobs successful; completed 2027-01-01T09:42:31Z |
| ZIP | [Artifact 18393184440](https://github.com/comzulca/Aster-desktop/actions/runs/53118491590/artifacts/18393184440), 66,515,838 bytes, expires 2027-01-15T09:42:24Z |
| ZIP SHA-256 (Actions metadata) | `634dcef2207d57e1c4cbccadf43be02d4591f6712463a67347a03d6226802355` |
| EXE | `Aster Desktop_0.2.5+7_x64-setup.exe`, 89,902,618 bytes, Authenticode `NotSigned` |
| EXE SHA-256 ([packaging job](https://github.com/comzulca/Aster-desktop/actions/runs/53118491590/job/164492263324)) | `7d3e5364bd50742fe87b3efeb5ea09383bf80df86cd03a6be15edc25b77602c6` |

This prior actual-main build passed the fifteen codec and six resource probes, CPU receipt and packaged speech probe. Metadata and log values were observed, not independently verified against downloaded bytes. Verify the ZIP and extracted EXE separately before testing, and match the embedded source in About Aster. If the artifact expires, use only a retained byte-matching copy or obtain a new source-bound receipt. Keep Windows protections enabled; do not enter a real API key. The 10 December artifact and other earlier receipts below remain historical.

## Current Alpha capabilities

| Area | Current source boundary | Evidence limit |
| --- | --- | --- |
| Chat and credentials | GPT-6 Luna · Standard; default profile cannot send or accept a real provider key. Separate `luna-live-acceptance` feature is text-only. | [Luna contract](providers/luna-text.md); no live account acceptance. |
| Attachments and history | No new chat attachment import; existing protected history/derivatives remain viewable locally. Legacy Meta content is not Luna context. | Codec and resource probes do not qualify live media; full-window compaction remains unavailable. |
| Local data and reminders | Projects, vault and UTC Scheduled Tasks; reminder-to-draft is explicit and never sends. | Hosted fixtures; no owner-installed or background automation qualification. |
| Local Addons | Word/Excel/PowerPoint Studio local export review; inert skill/plugin previews; isolated connector previews. | Live Gmail/Drive/Calendar/Outlook/Slack disabled in default; Office picture feature separate. GitHub has separate explicit read/auth routes, not runtime writes. |
| Dictation and Windows UI | Local CPU dictation and offline composer; protected-data and Windows prerequisite checks. | Physical microphone, installed WebView2/GUI and owner Windows acceptance remain separate. |
| Finance and release | Financial policy 4 / IPC 6; unresolved charges retain original provider/account identity; automatic startup release discovery disabled for Alpha. | No provider billing, signing, stable-release or production qualification. |

See [local Alpha workflows](SETUP-AND-USE.md#local-alpha-workflows) for operating guidance. The dated sections below retain their original source, evidence, results and limitations.

## 10 December 2026: v0.2.5.7 Alpha engineering build

This repository's unsigned Windows x64 build from `main` uses the **GPT-6 Luna** profile for offline QA. It does not accept a real provider key or send live requests.

| Item | Recorded value |
| --- | --- |
| Checked-out source | [`5183891f67f1c054914063a6d736ffb42c171901`](https://github.com/comzulca/Aster-desktop/commit/5183891f67f1c054914063a6d736ffb42c171901) |
| Hosted CI | [Main push run 48643642691](https://github.com/comzulca/Aster-desktop/actions/runs/48643642691), attempt 1, all five jobs passed |
| Package metadata / Windows product version | `0.2.5+7` / `0.2.5.7` |
| Windows x64 ZIP | [Actions artifact 16456946003](https://github.com/comzulca/Aster-desktop/actions/runs/48643642691/artifacts/16456946003), expires `2026-12-24T21:09:44Z` (UTC) |
| ZIP SHA-256 (Actions metadata) | `053468bce1f819684770193b0f911a4014ce4915490259222312bf579213edc0` |
| Installer | `Aster Desktop_0.2.5+7_x64-setup.exe` (90,560,294 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([packaging log](https://github.com/comzulca/Aster-desktop/actions/runs/48643642691/job/149510388525)) | `0ef06c57568f0068e473d97834747665dcce5f36f8e8c0af92f8f2231f2d067e` |

The reviewed WinRT dependency check passed, and the packaged executable processed the synthetic two-page PDF. The PDF worker observes native completion within a shared deadline without removing the parent process timeout. These checks do not establish the original timeout's cause or qualify a signed release, an installed-app session or live inference. The ZIP and EXE hashes identify different files; each rebuild needs its own receipt.

[PR #145](https://github.com/comzulca/Aster-desktop/pull/145) limits ordinary Dependabot proposals that jump version series for `windows` and `windows-future`. It does not filter security proposals or change the reviewed versions. Dependabot closed [#143](https://github.com/comzulca/Aster-desktop/pull/143) and [#144](https://github.com/comzulca/Aster-desktop/pull/144) without merging them.

## 8 December 2026: v0.2.5.7 Alpha engineering build

This is the unsigned Windows x64 engineering build from `main` of **Aster-desktop**, not a signed release. The build contains the Scheduled Tasks keyboard-focus and stale-list recovery fixes and the dependency maintenance integrated through [PR #131](https://github.com/comzulca/Aster-desktop/pull/131), [PR #132](https://github.com/comzulca/Aster-desktop/pull/132), [PR #133](https://github.com/comzulca/Aster-desktop/pull/133), [PR #134](https://github.com/comzulca/Aster-desktop/pull/134), [PR #135](https://github.com/comzulca/Aster-desktop/pull/135). The Aster version did not change.

| Item | Recorded value |
| --- | --- |
| Checked-out source | [`73034a9c87ad1c96dd30f9481e2642c5197109ab`](https://github.com/comzulca/Aster-desktop/commit/73034a9c87ad1c96dd30f9481e2642c5197109ab) |
| Hosted CI | [Main push run 48131250944](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944), attempt 1, all five jobs passed |
| Package metadata / Windows product version | `0.2.5+7` / `0.2.5.7` |
| Windows x64 ZIP | [Actions artifact 16201368310](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944/artifacts/16201368310), expires `2026-12-22T18:59:49Z` (UTC) |
| ZIP SHA-256 (GitHub Actions metadata) | `6548736dfaf103fe43fbe60744af623663a486bf2a64bb083245952d120f09e0` |
| Installer | `Aster Desktop_0.2.5+7_x64-setup.exe` (90,581,176 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest in packaging log](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944/job/147720200694)) | `5df7b9060a4763d7248f6edb3b803730cc68bad3b22f98407d7fef617ac680ff` |

CI reported 422 frontend tests across 42 files, 626 passing Windows Rust library tests with five ignored, and two passing binary tests. The RustSec warning stayed visible (see [Chrono maintenance debt](#8-december-2026-chrono-maintenance-debt)); the installer’s synthetic checks did not confer production qualification (`qualificationComplete: false`). The ZIP and EXE checksums identify different files and are specific to this source and run. They come from GitHub Actions metadata and the packaging log; no independent download, installation or live-provider test is claimed. The unsigned Alpha does not accept a live OpenAI key.

## 8 December 2026: Chrono maintenance debt

[RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) is an informational unmaintained notice covering all Chrono versions; RustSec lists no patched version. The application has no direct dependency on Chrono. In [the lockfile](https://github.com/comzulca/Aster-desktop/blob/73034a9c87ad1c96dd30f9481e2642c5197109ab/src-tauri/Cargo.lock), Aster's Tauri runtime and build tooling reach `tauri-utils 2.11.0` → `serde_with 3.25.0` → optional `chrono 0.4.45`. Leave the warning and vulnerability gate in place. This is not a reason for an emergency release, another Chrono pin, or an audit exception.

**Windows x64 evidence at [`73034a9c87ad`](https://github.com/comzulca/Aster-desktop/commit/73034a9c87ad1c96dd30f9481e2642c5197109ab).** The [main run](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944) passed 5/5. The [Windows host audit](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944/job/147708468744) reported the advisory and passed; the [unsigned installer job](https://github.com/comzulca/Aster-desktop/actions/runs/48131250944/job/147720200694) downloaded Chrono and compiled `serde_with`, with no Chrono compilation recorded. A separate locked Cargo 1.97.0 resolution (Linux host, Windows MSVC target, exact application manifest, lockfile and vendored patch) found `serde_with` features `alloc,default,macros,std` and no Chrono node or `chrono_0_4`. An isolated positive control enabling the optional feature exposed both. The Windows build log corroborates the graph. This was not an inspection of the linked executable; downloads, broad metadata/SBOM membership and notice inventories do not establish linkage. Preserve existing notices.

Repeat this from the repository root on the next Windows x64 package run, alongside the actual installer build log:

```powershell
cargo tree --manifest-path src-tauri/Cargo.toml --locked --target x86_64-pc-windows-msvc --features tauri/custom-protocol --edges normal,build --prefix none --format '{p} | {f}' |
  Tee-Object -FilePath cargo-features-windows.txt
if ($LASTEXITCODE -ne 0) { throw "Cargo feature resolution failed" }
Select-String -Path cargo-features-windows.txt -Pattern '^chrono v', '^serde_with v'
```

Retain the full graph, the installer CI link, the exact commit and build feature flags. For the evidence above, the graph's normalized SHA-256 (absolute checkout root replaced with `ASTER_ROOT`, LF) is `b2df13e32d2bf602406d6ed6e1d1cc3f202522ede1328bf25d82ea1eb8fb2ff8`.

The published stable Tauri/`tauri-utils`/`serde_with` versions checked still retain this route. Try a compatible published removal in Aster-desktop2 first, then independently validate Aster-desktop and Aster-desktop3. Require the app lockfile to omit Chrono, the effective Windows graph to exclude it, and fresh Windows CI and packaging to pass. Reassess if the advisory changes or Chrono becomes active. Consider a time-limited, advisory-specific exception only if a future policy actually blocks CI before a compatible fix; it would require separate review and must not weaken vulnerability blocking.

## 7 December 2026: v0.2.5.7 Alpha engineering build

[PR #129](https://github.com/comzulca/Aster-desktop/pull/129) updated `serde_json` from `1.0.154` to `1.0.157` in the application Cargo lock and the standalone scheduler fixture manifest and lock. It addresses [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html) and [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) without suppressing the audit. The Aster version did not change. The installer includes the earlier composer fixes and is built from Aster-desktop, not Aster-desktop2 or Aster-desktop3.

| Item | Recorded value |
| --- | --- |
| Checked-out source | [`6d9ca10e187f42aee11db69adaba9660c4facb9a`](https://github.com/comzulca/Aster-desktop/commit/6d9ca10e187f42aee11db69adaba9660c4facb9a) |
| Hosted CI | [Main push run 47840622844](https://github.com/comzulca/Aster-desktop/actions/runs/47840622844), attempt 1, all five jobs passed |
| Package metadata / Windows product version | `0.2.5+7` / `0.2.5.7` |
| Windows x64 ZIP | [Actions artifact 16071188799](https://github.com/comzulca/Aster-desktop/actions/runs/47840622844/artifacts/16071188799), expires 21 December 2026 at 14:50:32 UTC |
| ZIP SHA-256 (GitHub Actions metadata) | `08ec41f4499c68631b864632fe0483267f956b183060fe2957b1a480f3a90dad` |
| Installer | `Aster Desktop_0.2.5+7_x64-setup.exe` (90,581,129 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest in packaging log](https://github.com/comzulca/Aster-desktop/actions/runs/47840622844/job/146716710019)) | `d7cb5a0f5d14cfc40877bba9630fde24cd2fba8d7838de61bd036142f5991d59` |

The frontend suite passed 418 tests. The Windows Rust library suite reported 625 passed, zero failed and five ignored, plus two passing binary tests. RustSec and the unsigned packaging job passed. The packaged synthetic attachment evidence retains `qualificationComplete: false`. GitHub Actions metadata and the CI manifest supply the hashes; no independent download or installation is claimed. The unsigned Alpha cannot accept an OpenAI key or send live requests. Installed WebView2 acceptance, physical microphone capture, signing and live-provider qualification remain separate.

## 6 December 2026: v0.2.5.7 Alpha engineering build

[PR #125](https://github.com/comzulca/Aster-desktop/pull/125) prepared the Alpha and streamlined the separately gated Luna setup. [PR #126](https://github.com/comzulca/Aster-desktop/pull/126) compacted the composer and lowered the toolbar; [PR #127](https://github.com/comzulca/Aster-desktop/pull/127) removed the transient internal scroll range from the height breakpoint and restored the textarea's visible keyboard focus in forced colours. The latter two changes did not change the version.

| Item | Recorded value |
| --- | --- |
| Checked-out source | [`b9b1f3e42bc256d8f1fbc13c259ef7431fec7801`](https://github.com/comzulca/Aster-desktop/commit/b9b1f3e42bc256d8f1fbc13c259ef7431fec7801) |
| Hosted CI | [Main push run 47685898168](https://github.com/comzulca/Aster-desktop/actions/runs/47685898168), attempt 1, all five jobs passed |
| Package metadata / Windows product version | `0.2.5+7` / `0.2.5.7` |
| Windows x64 ZIP | [Actions artifact 16004002840](https://github.com/comzulca/Aster-desktop/actions/runs/47685898168/artifacts/16004002840), expires 20 December 2026 at 19:02:00 UTC |
| ZIP SHA-256 (GitHub Actions metadata) | `e96517fa2d5ecd17ca626b8f9d7ee813d3fb720e63d95bec280ab3932876fcb6` |
| Installer | `Aster Desktop_0.2.5+7_x64-setup.exe` (90,579,593 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest in packaging log](https://github.com/comzulca/Aster-desktop/actions/runs/47685898168/job/146203341865)) | `e6317bcd628767bff440802fbfb6d32f5b6f47fbafff85e1d47c4e5489d53c34` |

The frontend suite passed 418 tests. The Windows Rust results were 625 passed, zero failed and five ignored in the library suite, plus two passing binary tests. The installer job also ran its packaged synthetic attachment worker cases. The composer fixes were checked in Chromium, including resize with an existing draft and keyboard focus in forced colours at 100% and 150% app zoom. These checks do not establish installed Windows/WebView2 visual behaviour, physical microphone capture, or live-provider qualification.

Hashes are from GitHub metadata and CI; this record does not claim an independent download. The unsigned engineering profile cannot accept an OpenAI key or send live chat requests. Use the [local setup guide](SETUP-AND-USE.md#luna-engineering-candidate) and keep [installed and live acceptance](qa/V0257-ALPHA-CANDIDATE.md) separate. This is not a stable release.

## 4 December 2026: Luna engineering build

[PR #122](https://github.com/comzulca/Aster-desktop/pull/122) reached `main` at [`7d90f220b5fb0baee290fb04589b3fd2133a9133`](https://github.com/comzulca/Aster-desktop/commit/7d90f220b5fb0baee290fb04589b3fd2133a9133). The [main push run 47424130387](https://github.com/comzulca/Aster-desktop/actions/runs/47424130387), attempt 1, passed all five jobs. The frontend suite passed 403 tests; the default Windows Rust suite reported 616 passed, zero failed and five ignored. The packaged restricted worker passed the synthetic two-page PDF case and the page-limit rejection. The fix preloads the PDF input stream without the WinRT DataWriter activation; it does not replace the Windows renderer.

| Item | Recorded value |
| --- | --- |
| Package metadata / Windows product version | `0.2.5+2` / `0.2.5.2` |
| Windows x64 ZIP | [Actions artifact 15890588424](https://github.com/comzulca/Aster-desktop/actions/runs/47424130387/artifacts/15890588424), expires 18 December 2026 at 21:19:50 UTC |
| ZIP SHA-256 (GitHub Actions metadata) | `e1b284395b71b10d9999744c3029c2ad52e1b5e8bc44cb9a8401535605448034` |
| Installer | `Aster Desktop_0.2.5+2_x64-setup.exe` (90,569,865 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest](https://github.com/comzulca/Aster-desktop/actions/runs/47424130387/job/145366831135)) | `3c97bda1d4661370fa8479b557fdd3152e0925a55bc78216d2a19649e9a17e2c` |

Verify both hashes and match the full source revision in **About Aster**; earlier packages can share the same name and version. This receipt records CI evidence, not an independent download, installed Windows acceptance, live-provider acceptance or a stable release.

## 2 December 2026: v0.2.5.2 engineering build

[PR #113](https://github.com/comzulca/Aster-desktop/pull/113) refreshes **Monthly usage** at the London month boundary even below the budget cap, using the native snapshot rather than resetting figures in the UI. It also distinguishes the built-in **Aster_obsidian** vault card from similarly named local packages. All five jobs passed in [main push run 46814394877](https://github.com/comzulca/Aster-desktop/actions/runs/46814394877), attempt 1: 300 frontend tests passed, and the Windows default Rust invocation reported 497 passed, zero failed and five ignored. The native attachment regression that had failed in the original PR run passed on main.

| Item | Recorded value |
| --- | --- |
| Checked-out source | [`f44dc171f83f43168504be942b01cf8d3c29bbaf`](https://github.com/comzulca/Aster-desktop/commit/f44dc171f83f43168504be942b01cf8d3c29bbaf) |
| Package metadata / Windows product version | `0.2.5+2` / `0.2.5.2` |
| Windows x64 ZIP | [Actions artifact 15573967491](https://github.com/comzulca/Aster-desktop/actions/runs/46814394877/artifacts/15573967491), expires 16 December 2026 at 05:28:49 UTC |
| ZIP SHA-256 (GitHub Actions metadata) | `1c2efe38e17aad8e32a99b81cb3613545329f75c4c5469189d121482b49a94ec` |
| Installer | `Aster Desktop_0.2.5+2_x64-setup.exe` (89,747,437 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest](https://github.com/comzulca/Aster-desktop/actions/runs/46814394877/job/143239219374)) | `858a70d7cdf9abec6ec231fee2e0efe7d5f9759c408c2fec006b954df0415da1` |

GitHub and CI reported these hashes. This record does not claim an independent download, installation or live Meta acceptance. Earlier v0.2.5.2 packages share the version and filename but have different source and digests. Verify the ZIP and EXE separately and match the full source SHA in **About Aster**. This is an unsigned engineering artifact, not a stable release; runtime automatic context compaction remains inactive.

### 2 December 2026: documentation-only rebuild

[PR #114](https://github.com/comzulca/Aster-desktop/pull/114) changed five Markdown files and no application code. The [separate main push](https://github.com/comzulca/Aster-desktop/actions/runs/46872062611), attempt 1, passed all five jobs. This is a fresh unsigned engineering rebuild of the same runtime, not a new version or fresh installed Windows acceptance. Use the original PR #113 record above when reproducing its exact package; never mix hash values across runs.

| Item | Recorded value |
| --- | --- |
| Source shown in About Aster | `2e42f1f0908eed8abdc0c6199c48826d3028a96e` |
| Package metadata / Windows product version | `0.2.5+2` / `0.2.5.2` |
| Windows x64 ZIP | [Actions artifact 15598908445](https://github.com/comzulca/Aster-desktop/actions/runs/46872062611/artifacts/15598908445), expires 16 December 2026 at 11:53:57 UTC |
| ZIP SHA-256 (GitHub Actions metadata) | `036a81189e9b1ce62ae27b290900104f2729b5e3600b2a2981ef9be767491a4f` |
| Installer | `Aster Desktop_0.2.5+2_x64-setup.exe` (89,747,437 bytes; Authenticode `NotSigned` in CI) |
| Installer SHA-256 ([CI manifest](https://github.com/comzulca/Aster-desktop/actions/runs/46872062611/job/143437520658)) | `ca5d212f73c6b4aee49bcc6b616ad6911b4cf1f37374817138a316e522f1265d` |

The hashes are reported by GitHub and CI; this is not an independent download or installation. For a later rebuild, verify that run's own repository, commit, ZIP and EXE digests, and confirm the full source commit in **About Aster**. Documentation-only rebuilds do not supersede an existing runtime acceptance receipt.

## 30 November 2026: v0.2.5.2 engineering build

[PR #108](https://github.com/comzulca/Aster-desktop/pull/108) merged at [`d8c05e333f3aecd0ee564a6aca78ddb44b42bb12`](https://github.com/comzulca/Aster-desktop/commit/d8c05e333f3aecd0ee564a6aca78ddb44b42bb12). The build retains IPC 6 and financial policy 4. **Refresh Projects** reads the catalogue without replaying a creation or assignment. **About Aster** shows the version, build type and complete source commit. The engineering package uses `0.2.5+2` for Windows product version `0.2.5.2`; the stable release lifecycle still uses base version `0.2.5`. There is no live context compaction or stable publication in this build.

The distinct [main run 46346065903, attempt 1](https://github.com/comzulca/Aster-desktop/actions/runs/46346065903) passed all five jobs: 276 frontend tests, 488 default Rust tests (four excluded from that invocation), and the separately executed Windows DPAPI Projects/history replay. The [Windows evidence](https://github.com/comzulca/Aster-desktop/actions/runs/46346065903/artifacts/15345210064) includes the source-bound result. It does not qualify the installed UI. The [first PR attempt](https://github.com/comzulca/Aster-desktop/actions/runs/46320673460/attempts/1) failed in the existing PDF test with OLE HRESULT `0x80080008`; the [same PR revision on attempt 2](https://github.com/comzulca/Aster-desktop/actions/runs/46320673460/attempts/2) and the separate main run passed. The cause remains unconfirmed. A subsequent local review ran 279 frontend tests (276 tracked plus three temporary synthetic cases), TypeScript and Vite, without a source change.

[PR #109](https://github.com/comzulca/Aster-desktop/pull/109) merged at [`1e31b47`](https://github.com/comzulca/Aster-desktop/commit/1e31b4763f39fc5d8e889656417deb26e45bc570) and changed documentation only. Its [separate main CI run](https://github.com/comzulca/Aster-desktop/actions/runs/46365360131) is tied to that checkout. The ZIP, EXE and installed acceptance baseline below remain tied to `d8c05e3`; do not use these checksums to verify an artifact from another run. [GitHub Releases](https://github.com/comzulca/Aster-desktop/releases) listed no stable Windows installer on 30 November 2026.

| Reviewed artifact | Value |
| --- | --- |
| Windows x64 installer ZIP | [GitHub Actions artifact 15344737714](https://github.com/comzulca/Aster-desktop/actions/runs/46346065903/artifacts/15344737714), expires 14 December 2026 at 03:37:15 UTC |
| ZIP SHA-256 | `53564e828117fd8fc80be13d3347047f935cf13d8827f1d255af29d00695dcd1` |
| Installer filename | `Aster Desktop_0.2.5+2_x64-setup.exe`; byte-identical alias `Aster_0.2.5.2_x64-setup.exe` |
| Extracted EXE | 89,849,015 bytes; Authenticode `NotSigned` |
| EXE SHA-256 | `a282ed6335ce99b6281c12e9afd3e6818c1a562c44a78991770270770c811b31` |

The ZIP and extracted executable were independently checked without running Setup. The [installed Windows checklist](qa/V0252-WINDOWS-PERSISTENCE-ACCEPTANCE.md) remains pending. Accept the installed build separately from the hosted checks; do not disable Windows protections or treat this artifact as a release. The [follow-up to the four residual findings](qa/RESIDUAL-BEHAVIOR-20261129.md#follow-up--30-november-2026) identifies their respective fixes.

## 29 November 2026: Windows security fixes and residual review

[PR #103](https://github.com/comzulca/Aster-desktop/pull/103) reached main at
[`03cb90d`](https://github.com/comzulca/Aster-desktop/commit/03cb90db5729bccfcd7a2d2eff60e49a2bcdc2a9).
All five jobs passed on the [separate main run](https://github.com/comzulca/Aster-desktop/actions/runs/46282390416).
The extracted Windows x64 installer was independently verified: 89,573,047
bytes, unsigned, SHA-256
`5cbac2aa34cee8177d1c660f444a2bc292662f147f17600f836f8aad3047e399`.
The same bytes can be saved as `Aster_0.2.5.1_x64-setup.exe` for manual testing.
The [CI artifact](https://github.com/comzulca/Aster-desktop/actions/runs/46282390416/artifacts/15319492814)
expires on 13 December 2026 at 16:34:59 UTC and is not a stable release.
The source distinguishes expiry from cancellation for native vault reviews,
requires verified form privacy for vault access, and rejects setup before
installation when its Evergreen prerequisite is absent or unusable. See the
[Windows security QA record](qa/V0251-WINDOWS-SECURITY-REMEDIATION.md) for
the prior installed-profile result, SmartScreen limitation, and remaining
Windows acceptance. The [residual-behavior review](qa/RESIDUAL-BEHAVIOR-20261129.md)
records open history, GitHub reader, and project-quota findings. No runtime fix
for those findings or live full-window compaction is implied.

## 28 November 2026

[PR #99](https://github.com/comzulca/Aster-desktop/pull/99) reached main at `3115186`. The manifests declare `0.2.5+1`, the numeric Windows product version is 0.2.5.1, and the host reports IPC 6 and policy 4. Projects and the local Markdown vault are included in this source. Live full-window compaction remains disabled. The candidate evidence below records the stage at which it was collected.

The vault settings page waits for the initial host status before enabling folder selection. It discards replies from a previous host session. Both the renderer and the Rust vault operation reject topic and note names beginning with `access_token`, irrespective of ASCII letter case. The [setup guide](SETUP-AND-USE.md#projects-and-a-local-markdown-vault) documents the bounded search.

The GitHub account popup checks that the reported connection state agrees with the account, selected repository and device authorisation fields. An inconsistent response leaves the account unverified. The native host clears the reconnect flag when it accepts a fresh device response for the current session. The renderer also requires recognised string values for status, attachment, transcript and customisation fields. See the [GitHub connection guide](setup/GITHUB-APP-V024.md#authorisation-and-account-switching-in-the-app).

## 27 November 2026: v0.2.5.1 engineering candidate

See the [v0.2.5.1 candidate contract and pre-CI evidence](qa/V0251-ENGINEERING-CANDIDATE.md). At the pre-merge checkpoint, the numeric Windows product version is 0.2.5.1 and the spending IPC version is 6; the earlier main and its artifacts retained the identities below. The full-window work remains an offline qualification path and no Windows installer or live feature is implied by these local results.

## 25 November 2026: Windows release lifecycle

[PR #90](https://github.com/comzulca/Aster-desktop/pull/90) reached main at [`e40943d`](https://github.com/comzulca/Aster-desktop/commit/e40943d0cecefd6ec64c9f87daf3a331f3c3b3a3). The [change contract](qa/RELEASE-LIFECYCLE-20261125.md) replaces the fixed 6 December cutoff in new builds with a 14-day grace period after a newer stable Windows release has a matching installer. All five jobs passed on [PR candidate `c602f83`](https://github.com/comzulca/Aster-desktop/actions/runs/45565643154). Its installer is an unsigned PR artifact, not an installed copy, a stable release or the [separate main build](https://github.com/comzulca/Aster-desktop/actions/runs/45570054196).

[PR #92](https://github.com/comzulca/Aster-desktop/pull/92) reached main at [`8f4069e`](https://github.com/comzulca/Aster-desktop/commit/8f4069e87dd718dc1e0bc527fd3fa0ecb24e4381). It accepts both exact installer filenames, with the original space or GitHub's dot, without changing the stable-version, architecture, upload or timing checks. [PR #92 CI](https://github.com/comzulca/Aster-desktop/actions/runs/45575027647) and the [synchronised documentation PR #91 CI](https://github.com/comzulca/Aster-desktop/actions/runs/45599379976) each passed all five jobs on their respective PR candidates. PR CI does not qualify an installer from main or constitute a stable release.

The [main run for `94baeec`](https://github.com/comzulca/Aster-desktop/actions/runs/45603586648) passed all five jobs and includes the installer-name fix from PR #92. The [Windows x64 installer from this run](https://github.com/comzulca/Aster-desktop/actions/runs/45603586648/artifacts/15018076220) is an unsigned engineering artifact, not a stable release, and does not start the 14-day clock.

[PR #96](https://github.com/comzulca/Aster-desktop/pull/96) reached main at [`971b0c1`](https://github.com/comzulca/Aster-desktop/commit/971b0c1d2dfea225af70bf9c2c13e0944893cfc4). When the host reports that the installed version has expired, Settings disables the native review buttons for Contributor terms and spending configuration. Saved history and reconciliation of pending charges remain available. The unsigned `94baeec` installer linked above predates this Settings fix. See the [PR checks](https://github.com/comzulca/Aster-desktop/actions/runs/45638484220) and the [separate main run for `971b0c1`](https://github.com/comzulca/Aster-desktop/actions/runs/45644541539). Neither run publishes a stable release.

[PR #87](https://github.com/comzulca/Aster-desktop/pull/87) addressed four findings from the 23 November review: microphone-release acknowledgement, decoder Job Object assignment at creation, preservation of known key identity during transient verification failures, and distinct guidance when Credential Manager cannot be read. [PR #88](https://github.com/comzulca/Aster-desktop/pull/88) changed the pnpm pin to 11.28.12 without changing resolved dependencies. [PR #89](https://github.com/comzulca/Aster-desktop/pull/89) added installed-payload provenance for all nine packaged speech resources to Actions; this does not add advisory coverage. Owner-operated Windows, physical microphone and live provider acceptance remain separate.

## 23 November 2026

All five jobs passed on [main `a8d6123`, attempt 1](https://github.com/comzulca/Aster-desktop/actions/runs/45232167632), after the dependency update in [PR #84](https://github.com/comzulca/Aster-desktop/pull/84) and interface preview in [PR #85](https://github.com/comzulca/Aster-desktop/pull/85). The unsigned Windows installer passed independent passive verification. The [security review and installer receipt](qa/SECURITY-REVIEW-V025-20261123.md) traces SPEC-0009 to the executed tests and identifies open defects in microphone lifecycle and credential handling. Full qualification remains open.

[PR #83](https://github.com/comzulca/Aster-desktop/pull/83) integrated v0.2.5 at `e348b63`. Dictation transcribes locally into an editable draft. The user classifies the text and reviews disclosure before sending. Returning to the app refreshes the saved credential state. All five jobs passed on [the final PR candidate](https://github.com/comzulca/Aster-desktop/actions/runs/45052852286), including the extracted installer speech probe. Physical microphone capture and installed Windows GUI acceptance still require an interactive session. [Setup and use](SETUP-AND-USE.md) · [Specification](specs/SPEC-0009.md).

The 12 direct frontend packages matched the npm latest tags. Updating the transitive lock moved @babel/runtime from 7.29.14 to 7.29.15 and undici from 8.12.4 to 8.13.1. Cargo updated anyhow, cookie, hashbrown, jiff, jiff-static, toml, toml_edit, toml_parser and walkdir in the [host lock](../src-tauri/Cargo.lock). Both QA locks resolved without changes. A second host resolution found zero compatible updates. Cargo retained older generic-array, toml, toml_datetime and toml_edit entries in the graph and the Windows ABI pin on windows-future 0.3.2. The three workflow actions matched their upstream stable releases.

## Earlier maintenance

Dependency maintenance, 20 November 2026. The source locks the Tauri Rust crate at 2.12.7, the JavaScript API at 2.12.5 and the CLI at 2.12.6. The test suite uses user-event 14.6.13. The frontend uses jsdom 31.0.1, Vite 8.3.8 and Vitest 5.1.1. [Integrated changes and CI for main `0766478`](RELEASE-NOTES-v0.2.4.md#dependency-maintenance--20-november-2026). [Retained dependency constraints](qa/DEPENDENCY-REVIEW-20261119.md).

**Earlier spending/Send maintenance:** [PR #70](https://github.com/comzulca/Aster-desktop/pull/70) implements the [spending/Send correction](qa/SEND-READINESS-20261105.md), IPC protocol 5 and unchanged financial policy 4. Its initial completed candidate run is `42109052799`, attempt 1, tested merge `8e92ef76a4e7910ae2193e87e7085c4910b58d1e` from head `c6974cd`. All five jobs and packaged probes passed. The PR delivery receipt separately binds final main source, run and installer hashes.

Reconciled 5 November 2026. The previous delivered software snapshot was [`57339a687125a0b1fd8d6cda787649b5a111fa65`](https://github.com/comzulca/Aster-desktop/commit/57339a687125a0b1fd8d6cda787649b5a111fa65), after [PR #68](https://github.com/comzulca/Aster-desktop/pull/68), with [main CI 42081672227, attempt 1](https://github.com/comzulca/Aster-desktop/actions/runs/42081672227). These identities describe the software artifact; later documentation revisions are not a new installer qualification.

## Capability and evidence matrix

The matrix below preserves earlier engineering evidence, including Meta-era runtime claims. For current Luna Alpha capability and acceptance boundaries, use the [current Alpha capability matrix](#current-alpha-capabilities), [Luna text contract](providers/luna-text.md) and [current setup](SETUP-AND-USE.md#luna-engineering-candidate).

| Area | Implemented behaviour | Evidence / remaining boundary |
| --- | --- | --- |
| Local dictation | Windows x64 v0.2.5, 30-second capture and editable transcript | Hosted CI transcribed a public recording with the extracted decoder. Current source waits for release acknowledgement and assigns the decoder to its Job Object at creation; physical microphone and installed Windows acceptance remain open. |
| Previous engineering installer | Unsigned Windows x64 v0.2.4 with spending/Send maintenance | Initial candidate: all five jobs, fifteen codec/six resource probes and twelve-resource passive verification PASS. Spending/Send delivery receipt for the earlier main installer: [PR #70](https://github.com/comzulca/Aster-desktop/pull/70). The earlier [57339a6 receipt](qa/FINAL-ENGINEERING-V024-20261105.md) remains historical; owner GUI acceptance is separate. |
| Policy and authentication | IPC protocol 6 / financial policy 4; sole Meta Contributor pair, current-key model retrieval proof, native terms review | Source and offline tests PASS. Proof is distinct from billing, eligibility, quota and an actual inference. |
| Historical 5 November policy renewal | Terms 2026-10-09, geography 2026-10-12, reviewed 2026-11-05; local deadline 2026-12-06T00:00:00Z | Legacy terms and financial replay preserved; fresh current review/configuration required. [Primary review](providers/META-POLICY-REVIEW-20261105.md). |
| Attachments | Additive native selection; previous documents/draft retained on cancellation or atomic rejection | Rust/frontend regressions PASS. Aggregate bounds and earliest five-minute custody remain; malformed/uncertain receipts fail closed. |
| Text, images and PDFs | Twelve direct extensions; complete eligible PDF originals and normalised images use the fixed media request contract | Actual packaged executable: fifteen codec cases and six resource probes PASS. No owner/live multimodal certification follows. |
| Protected data | Existing encrypted transcript and separate processed-media domains; originals/grants excluded from restored history | Current-user protection and replay fixtures PASS. OS paging/dumps, filesystem overhead and same-user rollback remain residuals. |
| Money | User-confirmed gross London calendar-month ceiling and two configurable remaining-budget warnings, conservative reservation, unknown-spend blocking | Expiry/range/activation, integer/replay/renewal and Send-prerequisite fixtures PASS. Host-bounded date, visible Settings errors and confirmed active/inactive status; no global invoice cap, fabricated FX, silent refund or reset. |
| Personalization | Separate local-only protected profile and local UI | Source/negative fixtures PASS; profile is excluded from provider/generation/tool payloads. Owner native privacy acceptance remains separate. |
| Skills/Plugins | Bounded inert catalogue/editor/import and isolated Muse-assisted draft generation | No general script, installer hook or arbitrary MCP execution; generation uses a separate native-reviewed ordinary request. |
| GitHub | Built-in dedicated-App authentication, account/repository selection and bounded read routes | Implemented source and synthetic checks; actual Aster live account connection is not inferred from Codex's connection. `mutationsAvailable=false`. |
| Mutation/storage foundations | 34 pure GitHub mutation, 27 capacity, 27 transcript-layout and eight lease cases executed in hosted Rust suite | Test-only foundations. No runtime mutation dispatcher, 4-GiB migration, reliable full-window count or automatic compaction. |
| Startup/rendering | Dark native/WebView setup, guarded reveal and bounded capture-only trace | One earlier owner recording is not repeated acceptance or a causal flicker cure. The 6,000/10,000-ms bounds remain. |

## Source-pinned limits

The following table retains earlier Meta-era limits and shared local bounds. For the active Alpha text-only source path, use the [Luna transport and limits](providers/luna-text.md#fixed-host-transport-and-limits); the historical media-request limit does not apply to Luna.

| Limit | Value / interpretation | Source |
| --- | --- | --- |
| Policy / IPC protocol | 4 / 6 | [policy.rs](../src-tauri/src/policy.rs), [host](../src-tauri/src/lib.rs) |
| User message | 32 KiB UTF-8; composed processed text must also fit admission | [policy.rs](../src-tauri/src/policy.rs), [host](../src-tauri/src/lib.rs) |
| Runtime continuation | 20 completed prior turns / 512 KiB text context | [policy.rs](../src-tauri/src/policy.rs) |
| Text-only serialised request | 512 KiB | [provider.rs](../src-tauri/src/provider.rs) |
| Complete media request | 24 MiB including inline/base64 representation; separate text/source checks still apply | [provider.rs](../src-tauri/src/provider.rs) |
| Completion | 8,192 tokens including reasoning; fixed streaming contract | [provider.rs](../src-tauri/src/provider.rs) |
| Per-process request admission | 32 conversation IDs, 64 request IDs, one active request | [policy.rs](../src-tauri/src/policy.rs) |
| Attachment batch | Four files, 8 MiB source each / 16 MiB total; earliest five-minute deadline | [attachments.rs](../src-tauri/src/attachments.rs) |
| Processed batch | 4 MiB each / 16 MiB total; 64 MiB RGBA; 20 PDF pages total | [attachments.rs](../src-tauri/src/attachments.rs) |
| Processed text | 128 KiB per file / 256 KiB batch parser bounds; smaller composed-message limits still apply | [processing](../src-tauri/src/attachment_processing.rs) |
| Saved transcripts | 128 conversations, 512 KiB per conversation; 64-MiB domain payload | [history.rs](../src-tauri/src/history.rs), [private_store.rs](../src-tauri/src/private_store.rs) |
| Processed-media store | Separate 128-MiB domain payload | [private_store.rs](../src-tauri/src/private_store.rs) |

The model's documented 1,048,576-token context and the owner's proposed 4-GiB transcript preference are not implemented runtime capacity. Payload quotas are not exact disk/ciphertext occupancy. Exceeding current limits denies; it does not silently trim or implement compaction.

## Qualification limits

For v0.2.5 main `a8d6123`, CI recorded 200 frontend tests, 422 default Rust tests and two separately passed disposable credential cases. The packaged app passed 15 codec and six resource probes. The Rust advisory check reported three informational warnings. The native speech distribution falls outside the Cargo and pnpm advisory scans. See the [full results and open obligations](qa/SECURITY-REVIEW-V025-20261123.md).

### Earlier v0.2.4 spending and Send evidence

The initial complete maintenance run reported 184 frontend PASS and 414 default Rust PASS / two ignored. The two explicitly named disposable Credential Manager cases were then executed separately and passed; this is not native credential-entry GUI or the owner's real-key evidence. Strict Clippy passed. RustSec passed with the existing two allowed warnings, not a warning-free or GLib-remediation claim.

A separately authorised local synthetic Meta text stream returned HTTP 200, final stop, DONE and consistent usage (78 prompt / 1021 completion / 1099 total tokens). This is service evidence only: owner-installed startup/visual/native confirmation, live multimodal/GitHub/account/invoice qualification, all 42 compound protocols, signing and production remain independent. The [GLib deferral](qa/GLIB-UPSTREAM-DEFERRAL-20261009.md) remains OPEN. Keep original failures and dated receipts; no result is transferred to changed application source.

[Operating guide](SETUP-AND-USE.md) · [Build procedures](BUILDING.md) · [Earlier v0.2.4 index](V0.2.4-DOCUMENTATION-INDEX.md) · [Earlier reconciliation](qa/DOCUMENTATION-RECONCILIATION-20261105.md)
