# Aster paired remediation contract — 30 November 2026

This slice addresses the reviewed availability, disclosure-of-local-view,
dependency maintenance and Windows coexistence findings. It does not
change Meta request admission, spending gates, project authority, protected
record formats in the primary app, or the terms of a release.

| ID | Regression requirement | Validation |
| --- | --- | --- |
| PAR-01 | A transient startup status, stream subscription or saved-history read failure cannot enable writes or trap the application until restart. An explicit retry reads once without duplicating a subscription or discarding unsent input. | Test the shared renderer against a synthetic bridge; require the complete exact-revision Windows CI separately. |
| PAR-02 | Failed Projects refreshes retain the selected verified view and show staleness. Reject a catalogue write until a valid read; do not repeat an ambiguous write automatically. | Inject failed and malformed reads and verify filtering, write denial and recovery in renderer fixtures. |
| PAR-03 | Resolve the live SHA-2 0.11 track to 0.11.3; the old 0.10 track and unrelated graph entries are unchanged. | Match the [official registry index](https://index.crates.io/sh/a2/sha2), run locked resolution and the freshness-qualified Rust and packaging gates. Yanked does not by itself mean a vulnerability. |
| PAR-04 | The newest completed release lookup outcome is not the durable expiry decision. Report missing, unavailable, successful empty and matching-installer results separately. A failed lookup cannot clear a retained expiry. | Use the [release status checks](RELEASE-CHECK-STATUS-20261130.md); no live authentication, installer retrieval or token handling. |
| PAR-05 | The secondary Windows product uses different installer, local-store and credential identities; the primary identity remains compatible with existing installations. No copying or importing of prior data or credentials. | Validate packaging/installer guards in CI, then separately qualify two installs, upgrade/reinstall and uninstall in the same disposable Windows account. |

Keep GLib and other existing separately recorded RustSec warnings outside this
change. Private release discovery is not deployed by this change: private
GitHub Releases need a separately authorized source of trusted metadata. The
UI reports unavailability rather than certifying the absence of a newer
installer. Do not embed access tokens or change repository visibility.

Do not treat a green engineering archive as signed production distribution or
as evidence of the full installed Windows acceptance. Run the two-product
coexistence test with synthetic data and separately approved test accounts;
do not modify a real account's records or protections.
