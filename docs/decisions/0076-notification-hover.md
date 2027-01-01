# Give people time to read a notification

Accepted · [#68](https://github.com/ziacik/amelie-desktop/issues/68) · Amends automatic dismissal in [ADR 0071](0071-notifications.md).

## Rationale

A reminder can vanish while someone reads it or moves toward a button. Requiring a click to keep it visible would interfere with actions and require learning a separate gesture.

## Decision

Pause the visible revision's automatic dismissal timer anywhere inside the card. Store the remaining monotonic duration once on entry. Moving between the text, padding and buttons leaves that duration intact. Resume it when the pointer leaves or that revision stops being displayed. A replacement gets its own timer.

## Consequences

An untouched card expires on the original schedule. A pointer resting on the card can keep it visible indefinitely. Actions, dismissal, withdrawal, snoozing and keyboard focus continue to work independently. [Queue tests](../../compositor/src/notifications/queue.rs) check exact deadlines. The [private trial](../../scripts/test-notifications.sh) exercises stationary reading, motion, focus and sender signals.
