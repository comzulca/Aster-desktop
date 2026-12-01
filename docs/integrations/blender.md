# Local Blender preview, protocol 1

Integration base reviewed on 30 November 2026: Aster-desktop2 main at 8ae9147313a7db820746a01cc1cd84c3b80f7a30. The existing React catalogue edits inert packages. The Tauri main-window allowlist, Rust native review and exclusive operation lease own executable actions. A model, imported JSON and a saved preference cannot approve a process.

| Requirement | Acceptance |
| --- | --- |
| BL-1. Open Addons → Plugins → Blender → Manage Blender and request a camera preview. | After native approval, one factory scene produces a 320 × 180 PNG in the panel. Refusal starts no process. |
| BL-2. Resolve Blender from the Windows Program Files known folder. | Prefer the newest supported standard installation (5.3, 5.2, 4.5). Reject redirected paths, portable copies and missing executables. |
| BL-3. Keep the operation local and bounded (SEC-02, SEC-09, SEC-13). | Fixed CLI, factory preferences, offline mode, automatic scripts disabled, CPU Cycles, four samples, two threads, 90-second render ceiling. No caller path, script, arguments, project, network endpoint or provider. |
| BL-4. Protect notes, credentials, profile and history. | Child environment allowlist and fresh temporary profile. Only the synthetic preview is returned. No persistent grant or automatic retry. The host rejects non-regular or redirected preview files and malformed PNG framing. The panel reports success only once WebView has decoded the image. |

The trusted computing base includes Windows, administrators and the installed Blender distribution. Blender offline mode is an application setting. The child runs as the Windows user. This connector is scoped to the built-in synthetic scene. It does not attach to an existing GUI session or load .blend files. A forced machine shutdown can leave temporary synthetic data. Keep this source candidate separate from installed Windows acceptance.

## Integration regression

Keep both the Blender action and the read-only release status in the shared Bridge contract. Check incomplete, oversized and incorrectly framed preview output and renderer image errors. The Windows workflow requires a successful result from the exact real-render test. A zero-test Cargo invocation does not qualify.

## Windows acceptance

1. With a standard Blender installation, open Addons → Plugins, choose Manage Blender, then Render test scene. Cancel the native review. Confirm that no Blender process starts.
2. Repeat and approve the exact installation. Verify a cube preview appears. Repeat with the app offline and without a Meta key.
3. Repeat with no supported installation. Verify the missing-installation message. An installation only on PATH must also be rejected.
4. While rendering, check that a second render cannot start. Check that the test leaves the active Blender session and user projects intact.

[Blender CLI](https://docs.blender.org/manual/en/4.5/advanced/command_line/arguments.html) · [Blender Python API](https://docs.blender.org/api/4.5/index.html) · [Cycles](https://docs.blender.org/manual/en/4.5/render/cycles/index.html)
