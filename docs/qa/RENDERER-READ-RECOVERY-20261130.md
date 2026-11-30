# Renderer read recovery — 30 November 2026

Scope: the shared Aster-desktop and Aster-desktop2 renderer. A static CI pass
or headless fixture does not qualify an installed Windows build. No new IPC,
provider call, native mutation, store migration, or permission is introduced.

- **RR-01 — local startup recovery (SEC-02, SEC-08, SEC-11).** An initial
  subscription failure, unreadable host status, or unavailable saved history
  must not enable privileged actions or trap the user until restart. Offer an
  explicit, single-flight Retry native host check. Reuse any existing stream
  subscription; validate both status and the startup history read before
  enabling the normal UI. Keep a draft entered while unavailable. Do not
  dispatch, repeat, or approve an inference request.
- **RR-02 — preserve Projects scope on read failure (SEC-08, SEC-11).** A
  failed or malformed catalogue read must not silently expand a selected
  project into all conversations. Keep the last valid view, identify it
  as out of date, and disable project creation/assignment until a fresh,
  validated read. Clearing a project filter remains a separate user action.
  A failed readback after a potentially committed write must never repeat that
  write. Do not reuse cached project metadata to cross host sessions.

Verification: use a fake native bridge with synthetic saved conversations.
Inject transient status/history failures, a rejected subscription,
overlapping retry intent, a stale Projects catalogue, a failed readback, and
malformed catalogue data. Assert that the original native authority checks
remain, recovery is local and read-only, and no provider send occurs. Run the
full frontend suite and hosted Windows gates on the resulting candidate.
