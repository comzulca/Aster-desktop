# Aster Desktop v0.2.5.7 Alpha

Baseline main revision: `16ffeff9076a5c863c18c9fc36567d132bfdd583`. This is an Alpha candidate, not an official Beta
announcement or stable release. Windows reports `0.2.5.7`; the package
metadata uses `0.2.5+7`. Verify the exact source revision in **Help → About Aster**.
The [2 January source and installation checkpoint](../ENGINEERING-STATUS.md#2-january-2027-source-and-installation-checkpoint) distinguishes the current source from completed unsigned offline installers. The revision above is the original acceptance-plan baseline, not an installer source or a new acceptance result.

## First-run acceptance

- **B57-01. Ready without a restart:** In a credential-enabled Windows
  qualification build, open **Settings → Usage → Set up key in Windows**. Enter the
  key in the native Windows dialog and approve verification. If the key can
  access the configured model and the other setup requirements are already
  met, return to the chat and send without a separate Validate action.
- **B57-02. Actionable setup:** A new or changed key may need current provider
  terms and a confirmed spending limit. Show the authoritative next step.
  Continue only after these are complete. A refused, invalid, incompatible
  or unverifiable key must not give a false ready state or send a chat.
- **B57-03. No implicit send:** Saving or validating a key never submits the
  chat draft. Aster must retain the draft and wait for a separate user
  action, present the exact request and cost for native approval, and
  reserve budget before dispatch. Closing or cancelling approval must not
  send the request. History remains local unless explicitly eligible.
- **B57-04. Credential boundary:** Windows owns secret storage and native key
  entry. No key bytes enter renderer state, normal IPC, the test harness,
  logs, evidence, or GitHub Actions. Do not paste a key into chat to get help.
  Do not add network privileges or enable unrelated features for Beta.

The reviewed provider contract is OpenAI’s [GPT-6 Luna model](https://developers.openai.com/api/docs/models/gpt-6-luna) and [Responses API](https://developers.openai.com/api/reference/resources/responses/methods/create). Model access from a specific API project still requires validation.

## Installed composer visual acceptance

**Not run in installed WebView2.** Chromium checks for PRs #126 and #127 do
not replace this exercise. In a disposable Windows profile with no key:

1. Record the artifact identity, Windows display scaling and WebView2 version.
   Check that the compact composer and its entire toolbar remain in view.
2. Enter a short multiline synthetic draft. Resize across the compact-height
   boundary without typing again. Verify the draft and selection survive,
   there is no new internal scroll range for short lines, and long drafts
   still scroll. Repeat at 100% and 150% app zoom. Test Windows display
   scaling separately from Aster's zoom.
3. In a Windows contrast theme, Tab to **Message for Aster**. Its composer
   outline should be visible. Move to **Reasoning effort** and check its own
   indicator. Open the menu and press **Esc** to verify focus returns to its
   trigger. Do not enter a key or send to a provider for this check.

## Qualification gates

1. **Source, fixture and hosted Windows CI:** check frontend readiness,
   exact request construction, no automatic dispatch after key entry,
   negative states and regression tests. Standard CI packages an unsigned,
   offline engineering installer. The separate `luna-live-acceptance`
   profile is exercised independently without credentials or provider calls.
2. **Signed Windows installation:** bind installer and installed executable to
   the reviewed source, trusted publisher and SHA-256. Use a disposable
   profile for clean install and upgrade checks; distinguish package
   signature from a checksum and confirm both.
3. **Live provider canary:** only after separate approval, use a restricted
   project key for the configured model, no real user data and a low Aster
   budget. Verify key entry once, provider terms and spending, local draft
   preservation, cancellation with no dispatch, and one separately approved
   fictional request with reconciled usage. If the key lacks access to Luna,
   stop and record that separately. Do not retry or silently switch models.
4. **Promotion decision:** record exact revisions, run attempts, installer
   digests, Windows version, verification and any gates not run. Do not
   label the candidate official Beta or publish a stable release on the
   basis of unsigned CI alone.

See the [security policy](../../Aster_security.md) for native custody and signed
qualification, and the [setup guide](../SETUP-AND-USE.md) for local QA.
