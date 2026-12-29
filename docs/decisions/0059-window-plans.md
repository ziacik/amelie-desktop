# Authorize one step at a time in a reviewed window plan

Accepted · 2026-12-29 · [#33](https://github.com/ziacik/amelie-desktop/issues/33) · Extends [local proposals](0057-local-proposals.md) and retains [one pending approval](0012-approvals.md).

## Rationale

Arranging two windows may require moving the second window to the first display. Moving all windows of an app requires a precise membership snapshot. The user needs to see these effects together, stop a plan between steps and understand a partial result. Reversing earlier work after a failure could overwrite newer manual changes.

## Consequences

- The provider can request a pair or the windows of one app. [Focus](../../src/proposal/resolve.rs) binds selectors locally. Keep distinct application identities separate for bulk moves. Reject missing attached targets. Show alternative pairs and destinations before a separate confirmation.
- [Smithay](../../compositor/src/focus/preview/arrange.rs) stores an ordered list of exact actions and expected outputs behind each choice. Reject plans exceeding 64 steps, 255 choices or 2,048 total steps across choices. Never shorten the reviewed membership.
- [Sequence](../../actions/src/dispatcher.rs) retains the immutable order and a one-use capability for only the next step. Consume it before attempting the operation. Only success issues the next token, with the original 60-second deadline. Lock or grant changes invalidate it.
- Recheck the exclusive launcher, seat, live windows, expected outputs, size constraints and the first partner before acting. A move which would carry unreviewed dialogs is denied. A manual move still carries the family.
- [Focus](../../src/proposal/progress.rs) requests each step after the previous acknowledgment and a short pause. Esc stops the remainder. Show completed, failed, unconfirmed and skipped steps. Never infer success from a timeout, retry automatically or roll back earlier changes.
- The [fake desktop](../../actions/tests/desktop.rs) checks capabilities and replacement handles. [Native clients](../../compositor/src/focus/tests/proposals.rs) exercise composed pixels on two virtual displays, cancellation, a late arrival and a disappearing target without a live provider.
