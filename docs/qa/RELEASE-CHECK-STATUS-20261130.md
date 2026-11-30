# Read-only release check status (2026-11-30)

## Scope and authority

Baselines: primary main `c931f31`, secondary main `34025fd`. Apply
[Aster_builder verification](../../src-tauri/resources/aster-builder/references/verification.md)
and [SEC-05, SEC-06, SEC-08, SEC-10 and SEC-11](../../Aster_security.md).
The original [Windows lifecycle contract](RELEASE-LIFECYCLE-20261125.md)
continues to decide availability and gates. This follow-up reports the
outcome of the existing bounded release lookup, not a new capability to
check, download or install updates.

- **LC-STAT-01:** Help → Status shows the latest in-process outcome:
  not checked yet, no qualifying newer stable Windows installer found,
  newer installer observed, or check unavailable. An unavailable lookup
  (including GitHub not exposing private Releases without authentication)
  must not be described as a successful empty lookup. An exhausted scan
  without qualifying evidence is also unavailable.
- **LC-STAT-02:** Report an earlier verified expiry separately from the
  latest lookup result. A failure, empty check, restart, or later qualifying
  publication cannot erase or move that date later. No deadline is inferred
  from an empty/failing lookup. The renderer cannot set it.
- **LC-STAT-03:** Add only a closed version-1 status read scoped to the
  trusted bundled WebView. The result is a bounded enum and UTC timestamp
  or null, not release content, URLs, network errors, secrets, or user data.
  Refresh in Help rereads local state only. It does not trigger a GitHub
  request, even on failure. No credentials, fallback source or metadata
  service; no download, upgrade or network changes beyond classifying a
  bounded incomplete result. Keep AppStatus protocol 6 unchanged.

## Threat to acceptance

| Threat / obligation | Control | Acceptance |
| --- | --- | --- |
| Inaccessible or incomplete source mistaken for no update (SEC-05/11) | Native status projection from the existing lookup outcome | Empty success and failed/incomplete scan are distinct, including after restart |
| Failed later scan extends or erases previously verified expiry (SEC-10/11) | Existing earliest qualifying persisted evidence; outcome stored in process only | Observe a deadline; record a later observation, unavailable and empty; deadline and dispatch cutoff remain unchanged; restart retains cutoff |
| Renderer, content or model triggers lookup, spoofs status or expands egress (SEC-06/08) | Trusted main WebView-only parameterless read; typed native receipt and strict renderer validation | Fixed invoke, capability allowlist, malformed/open-ended receipts rejected; no browser or Meta call and no credential requirement |

This is a source candidate. Private release delivery remains unqualified;
a separately reviewed release metadata policy is required to enable it.
A source/test result is not installed Windows or live-network evidence.
