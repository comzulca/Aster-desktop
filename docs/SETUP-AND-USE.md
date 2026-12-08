# Set up and use Aster Desktop

> For the current v0.2.5.7 Alpha build, start with the [main installer and checksums](ENGINEERING-STATUS.md#8-december-2026-v0257-alpha-engineering-build) and the [Windows acceptance checklist](qa/V0257-ALPHA-CANDIDATE.md). The earlier Meta instructions below are historical. Do not enter a real key in the unsigned CI installer.

## Luna engineering candidate

The current Alpha reports Windows version `0.2.5.7` and package metadata `0.2.5+7`. Match the full source commit in **Help → About Aster**. Earlier installers and the other Aster repositories can share this version and filename. Use the Aster-desktop artifact from the current receipt: it includes the composer fixes, the Scheduled Tasks follow-up and the current dependency maintenance. These builds share the Windows application identity `com.comzulca.aster-desktop`; use a separate Windows user profile or a disposable VM to compare installations. A diagnostic installer from a pull request normally identifies its test-merge checkout, not the pull request branch head.

1. Close Aster and use the [v0.2.5.7 Alpha main build and checksums](ENGINEERING-STATUS.md#8-december-2026-v0257-alpha-engineering-build). Verify the downloaded ZIP and extracted EXE separately with `Get-FileHash -Algorithm SHA256`. If the artifact expires, use only a retained byte-matching copy or obtain a newly verified build with its own receipt. Install the [Windows prerequisites](BUILDING.md#windows-setup-prerequisite) first, then record the source commit and build type from **Help → About Aster**. If Windows blocks Setup, retain the message and keep protections enabled. Automatic startup release discovery is disabled in this engineering profile.
2. Leave provider credentials unset for local QA. The default profile shows **GPT-6 Luna · Standard**, but **Settings → Usage** shows **Live provider unavailable** instead of allowing native key entry. **Provider billing profile** is not a key-entry screen and does not activate live chat. New chat attachments, automated package generation and automatic context compaction are unavailable. Test Projects, the local Markdown vault and local dictation with synthetic data; these checks do not send chat requests.
3. For an upgrade check, use a disposable Windows profile with synthetic legacy data. Reopen a saved Meta conversation and confirm it remains readable locally without becoming Luna context. Check separately that a simulated unresolved Meta reservation remains associated with the original provider and account, and is not cleared by switching profiles. Do not reset protected records or enter real billing data to run these checks.
4. Live inference is a separate acceptance exercise: the gated Windows profile uses OpenAI Responses for text only. Do not use a Meta key or a credential restricted to another application. A live attempt requires its own approval, eligible content, native disclosure review and budget checks. The default engineering artifact cannot qualify that path.
5. To check the visual update, resize the chat with a multiline draft and use the Reasoning menu by keyboard; **Esc** returns focus to its trigger. In Windows high contrast, tab to **Message for Aster** and check for a visible outline around the composer. The CSS fixes were checked in Chromium; [installed WebView2 visual acceptance](qa/V0257-ALPHA-CANDIDATE.md#installed-composer-visual-acceptance) remains separate.

## Earlier Meta v0.2.5.2 engineering build

The remaining sections retain the earlier Meta-build instructions and shared local workflows. Meta key entry, content classification, chat attachment import and release checks are not setup steps for the current Luna engineering artifact. The Projects **+** and the disabled chat composer **+** are separate controls.

This guide covers 0.2.5.2 engineering source including the dictation and credential fixes in [PR #87](https://github.com/comzulca/Aster-desktop/pull/87) and the Windows version lifecycle in [PR #90](https://github.com/comzulca/Aster-desktop/pull/90). A previously installed v0.2.5 build may not include these changes. See the [dictation specification](specs/SPEC-0009.md).

## Dictate a draft

Select the microphone beside the reasoning selector and approve the native microphone prompt. Speak into the default Windows input device. Select **Finish dictation** to transcribe. Capture is limited to 30 seconds. Review the text in the composer before sending it. Dictation uses the bundled multilingual CPU model and works independently of Meta authentication.

Windows desktop microphone access and the x64 Microsoft Visual C++ runtime, including VCOMP140.dll, are required.

### After cancelling dictation

**Cancel dictation** discards the pending transcript. Aster waits for the original capture to confirm release; a stop acknowledgement alone is not enough. If release is unconfirmed, check the Windows microphone indicator and follow Aster's restart guidance before dictating again.

## Install on Windows

**Windows prerequisite for installers built with the PR #103 setup check:** Microsoft Edge WebView2 Evergreen x64 must already be installed and usable by the Windows account that will open Aster. Setup does not download a runtime. If it reports a missing or unusable prerequisite, install or repair the [official Microsoft runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download-section) for the same account before retrying. In an offline test guest, use the signed standalone Microsoft package; if it fails there, keep the failure evidence and do not bypass Windows protections. See [Windows setup prerequisite](BUILDING.md#windows-setup-prerequisite).


As of 30 November 2026, [GitHub Releases](https://github.com/comzulca/Aster-desktop/releases) lists no stable Windows x64 installer. When a stable build is published, use Releases for normal installation. Do not use an engineering artifact as a stable substitute.

For manual testing, close Aster and use the [2 December v0.2.5.2 engineering build and checksums](ENGINEERING-STATUS.md#2-december-2026-v0252-engineering-build). Its package metadata is `0.2.5+2` and its numeric Windows product version is `0.2.5.2`. Match the full source revision in **About Aster**: older v0.2.5.2 installers share this version and filename but do not include the PR #113 fixes. The [docs-only rebuild after PR #114](ENGINEERING-STATUS.md#2-december-2026-documentation-only-rebuild) also includes the PR #113 runtime changes, but its embedded commit and hashes are different. The unsigned test installer comes from GitHub Actions, where the ZIP has limited retention. Verify the ZIP and extracted executable against their separate checksums; renaming the verified executable does not change its hash. If the ZIP has expired, use a retained copy only if it matches the published checksum, or obtain a newly verified engineering artifact with its own source and checksums. If SmartScreen stops it before Setup opens, retain the exact
notice and leave Windows protections unchanged. If Setup opens and offers
**Add/Reinstall components** for the same version, use it to reinstall without
a separate uninstall. Reopen Aster after successful setup.

For a test report, open **Help → About Aster** (also **Settings → About**) and record the version, build type and complete source commit. Compare the commit with the verified artifact manifest. A PR diagnostic installer displays the exact checkout used by CI, which is normally the PR test-merge commit, not the branch head. A local development build without packaging provenance says **Not recorded**. About does not verify the signature or replace the installer checksum.

## Configure before sending

1. Open **Settings → Usage**. Configure/change the direct Meta Model API key only in the native Windows dialogue, then use **Validate key in Windows** as needed. Never paste a key in chat, a repository, a prompt or an ordinary settings text field. Successful model retrieval proves current-key authentication/model visibility, not billing, quota or territorial eligibility.
2. In **Settings → Usage → Monthly spending policy**, enter the gross monthly GBP limit. Set the two warnings as percentages of budget remaining (defaults 10% and 5%) and review VAT (default 20%). Choose **Review monthly spending in Windows** and confirm the proposal for the London calendar month. In **Settings → Usage → Provider billing profile**, enter the exchange rate, safety margin, payment charges and a future expiry within the displayed 31-day limit. Choose **Review billing profile in Windows** and confirm. Both reviews are required before sending. Below the configuration controls, **Monthly usage** shows settled spending and the amount available after reservations. It refreshes from the local host at the start of each London calendar month, even below the limit. If the read fails, Aster keeps the last verified figures and checks again; it does not reset the balance itself. It does not show usage outside Aster or the Meta account balance.
3. Return to **Usage → Review terms and eligibility in Windows**. Read the complete native proposal and independently check account, territory and direct-API rights before confirming. Coding-harness subscription credentials restricted to that harness must not be reused in Aster.
4. Write a non-empty eligible message. Open the reasoning menu (initially **Medium**) → **Classify content** → **Synthetic** or **Eligible public**, choosing correctly for the complete message and attachments. Read the composer prerequisite notice if Send is disabled. Send opens a separate complete native disclosure review before dispatch. Personalization remains local-only.

The terms button intentionally displays a host-authored JSON proposal in a native read-only reviewer. It is an eligibility/terms operation, not a Meta inference response. Review version 1 binds one exact native operation and is not model approval.

### If a previously configured key needs attention

If Aster cannot read Windows Credential Manager, check access under the same Windows account and return to Aster to refresh the status. That warning does not mean the key is missing. If Aster reports the key as missing, check whether the generic credential `AsterDesktop/MetaModelAPI/v1` is listed.

**Validate key in Windows** checks model access with one request. A network interruption can leave a known key unverified without changing its identity. Revalidating that same known key does not itself reset Contributor consent or continuation. A changed or unrecognised key can require fresh consent and invalidate temporary attachments and continuation. Saved history, spending records and pending charges are preserved.

## Windows version lifecycle

A build with [the new lifecycle policy](qa/RELEASE-LIFECYCLE-20261125.md) checks public GitHub Releases for a strictly newer stable version with a matching Windows x64 installer. The installer must be uploaded, nonempty and named `Aster Desktop_<version>_x64-setup.exe` or `Aster.Desktop_<version>_x64-setup.exe`, using the numeric version from the release tag without its optional `v` prefix. The 14-day grace period starts when the first qualifying newer release and at least one matching installer are both available. For each matching installer, availability is the later of release publication and installer upload; if both filename variants are present, the earlier qualifying availability wins. A subsequent release does not restart the clock. A PR, CI artifact, prerelease or failed connection cannot start the clock. A connection failure does not erase a previously confirmed deadline. Aster does not download or install updates automatically.

When Aster reports `aster_version_expired`, use the current stable Windows installer. The expired build blocks new sends, Contributor attestation and spending configuration, even if the key and account otherwise qualify. When Settings reports an expired build, its Contributor and financial review buttons are disabled; saved history and charge reconciliation remain available. The deadline does not expire a Meta account, key or subscription. Older builds with the fixed **6 December 2026 at 00:00 UTC** cutoff retain it until replaced. If there is no stable release yet, follow the engineering replacement instructions in [Install on Windows](#install-on-windows); a merge or CI artifact does not update an installed copy. Do not downgrade over protected stores after the updated build has written v2 terms or budget records.

Terms revision: **9 October 2026**. Geographic policy revision: **9 November 2026**. Engineering review: **25 November 2026**. Existing financial dates and historical replay windows are preserved. If the updated build reports `contributor_policy_expired`, check the Windows date and time rather than resetting protected data.

**Help → Status → Windows release check** distinguishes not checked yet, no qualifying newer installer found, a newer installer observed, and checking unavailable. A private Releases endpoint, an interrupted lookup or a disabled check cannot establish that no update exists. A previously confirmed deadline is shown separately and retained across those outcomes. **Read local release status** only rereads cached host state; it does not trigger network traffic or a download. See the [release check status contract](qa/RELEASE-CHECK-STATUS-20261130.md).

## Add documents with +

`+` adds to the current unsent selection. Existing rows remain visible while Windows opens the selector. Cancelling retains the previous selection and draft. A known atomic rejection of the new addition retains the previous batch; an unknown/malformed receipt clears displayed IDs conservatively.

Select at most four files in the combined batch. For example, selecting two PDFs and later adding one text file produces three current attachments; it does not replace the PDFs. Remove one row explicitly to make room. The host validates the complete union, with 8-MiB per-source / 16-MiB combined source limits and a total of 20 PDF pages. Additional processed text/image/request limits can reject a send without truncating documents.

Custody remains temporary: the earliest five-minute deadline applies to the whole batch, and adding/removing/cancelling does not renew it. Expiry, chat switch, request consumption/review and restart can revoke originals; this is not cross-chat or disk persistence. Reattach when a new complete reading is required. Removal does not modify or delete the owner's original source file.

| Direct input | Extensions |
| --- | --- |
| Text | `.txt`, `.md`, `.json`, `.xml`, `.yaml`, `.csv`, `.tsv` |
| Images | `.png`, `.jpg`, `.jpeg`, static `.gif` |
| Documents | `.pdf` |

DOCX, XLSX and PPTX require safe external conversion to a complete PDF using the owner's trusted software. Check every page, sheet, slide and print range before selection. Aster does not invoke or require LibreOffice/Office conversion. Animated GIF, malformed/renamed files and over-limit input are denied. A PDF original may contain metadata or hidden content not obvious in the preview; a visible page is not a privacy guarantee.

Saved processed pages can be viewed locally through the native processed-page viewer. This does not restore an original or grant another provider disclosure. See the [attachment contract](providers/attachments.md).

## Spending, history and errors

The local ceiling and two warning thresholds use the policy confirmed for the current `Europe/London` calendar month. It is independent of external clients and Meta's invoice. Cancellation/failure after possible dispatch does not prove zero cost. Missing/invalid usage retains the reservation; any unresolved reservation blocks a new dispatch. Reconcile only against an independently checked final statement/dashboard amount for the exact pending request.

Saved conversations and processed derivatives use separate protected local domains. Conversation removal is a logical tombstone: encrypted recovery records and used quota may remain. It is not secure erasure or physical compaction. Aster distinguishes a declined or unverified removal from a verified removal followed by a display-refresh problem. Select **Refresh saved history** in **Settings → Local data** if the result could not be verified or the list could not refresh. This reads the list and does not repeat the removal. A verified removal hides the conversation immediately without waiting for the next conversation to load. Restarting, reinstalling or changing a credential is not a spending reset. Private-store integrity/capacity failures require review rather than deletion of records.

## Local features and GitHub

Personalization is retained locally and excluded from provider, generation and tool payloads. Skills/Plugins are bounded inert packages; generated content is an unsaved draft until explicitly saved. Enabling an entry does not grant tools or execute scripts.

### Projects and a local Markdown vault

Use the **+** beside **Projects** to create a local project. Use the project controls to associate the open saved conversation explicitly. Selecting a project filters the sidebar; it does not attach a folder, add request context, or move data to another account. The composer **+** is separate; it adds attachments only on builds that enable chat attachment import. To remove an assignment from a still-visible conversation, choose **No project** and save. Retiring a conversation hides its project assignment. When the 512-link catalogue is full, a new assignment can reuse one slot that the host verifies belongs to a retired conversation. An unavailable history is not treated as an empty one. This does not erase any history or reclaim the separate Projects journal allowance (1,024 events and 4 MiB). If the journal is full, stop rather than deleting protected files. After a retired slot has been reused, an older build that cannot read the combined event may refuse to open Projects. See the [compatibility and verification guide](qa/PROJECT-ASSIGNMENT-CAPACITY-20261129.md). If the Projects catalogue cannot be read, use **Refresh Projects** in the sidebar to read it again. Refresh never repeats creation or assignment. If an earlier save could not be verified, check the displayed assignment before making another change.

Open **Settings → Addons → Open Addons workspace → Skills → Aster_obsidian → Manage vault** and choose one local Markdown folder in the native Windows picker. Reconnect the folder after restarting Aster; the notes remain on disk. Enter a topic (for example, `Python`) and optionally filter note titles. A lookup checks up to 128 directory entries in one topic and displays up to three matching Markdown notes. If the lookup reaches its scan limit, an empty result covers only the entries checked. A narrower title filter can help when more than three checked entries match, but it cannot extend the 128-entry scan. Split a large topic into smaller folders if you need complete coverage. Opening a result shows the note in a separate native viewer. Use the topic or note creation buttons to review the exact local change before confirming. An expired review makes no change, leaves the vault connected, and requires opening a fresh review to try again. If Aster cannot verify that WebView2 form suggestions are disabled, lookup and editing are unavailable; disconnect remains available to revoke the grant. Choose a vault, topic and note name without credential-related prefixes such as `access_token`. An existing note is never overwritten by the creation route. The folder is ordinary Markdown; Obsidian is optional. These notes are not encrypted or synced by Aster. For private notes, use a folder with suitable Windows access controls that is not already synced by another app; do not store credentials.

Only the **Built-in skill** card can manage the vault. An imported skill with the same name is marked **Local package** and still adds instructions only. This preparation does not automatically retrieve notes for a conversation, send note contents to Meta, or let Aster edit an existing note. The v0.2.5.2 engineering build retains this workflow. See the [installed Windows acceptance checklist](qa/V0252-WINDOWS-PERSISTENCE-ACCEPTANCE.md) for the separate Projects and history checks.

For the built-in connector, use **Addons → Plugins → GitHub**, enable its catalogue preference, then start the explicit dedicated-App connection flow. Aster's own account/repository confirmations and credentials are separate from Codex's connection. Reconnect explicitly after expiry/restart; automatic token rotation/account restoration is unavailable. GitHub authentication/read sources are implemented, but actual live connection is not established by hosted fixtures. Editing the file path or branch clears the previous result without contacting GitHub. Choose **Read file locally** to request the new file. A verified result shows the path, branch, and blob SHA from its read receipt, separately from the editable fields. Runtime file changes, issues, PR creation and merging remain unavailable (`mutationsAvailable=false`). The [registration guide](setup/GITHUB-APP-V024.md) distinguishes historical owner decisions from current unverified account state.

For the local Blender connector, open **Addons → Plugins → Blender → Manage Blender**. No account, API key or provider call is needed. Select **Render test scene** and approve the Windows review to render the fixed factory scene. Aster does not open your active Blender project. See the [Blender acceptance checklist](integrations/blender.md).

See [current status](ENGINEERING-STATUS.md) for the remaining full-window compaction, 4-GiB migration, startup/flicker, native/live and production obligations.
