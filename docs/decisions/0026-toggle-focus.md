# Toggle Focus with Super

Accepted · [#19](https://github.com/ziacik/amelie-desktop/issues/19) · Extends [ADR 0025](0025-super.md)

## Rationale

The owner wants a second tap to dismiss Focus. Escape can cancel a proposal while leaving the launcher open. In a nested test the initial Iced layer also stayed open after receiving the Wayland layer close event.

## Consequences

- Either Super key toggles the standalone launcher, including one opened from the panel. The same cancellation rules apply in both directions. Two taps before dispatch cancel the queued launch.
- The compositor shuts down the write side of the [private Focus connection](0024-smithay-session.md). A launcher thread waits for that signal without reading proposal replies. The launcher exits and the [window stack](0018-layers.md) restores keyboard focus.
- Dismissal never confirms a proposal and cannot recall an already submitted request. Panel activation and nested F7 retain their existing behavior.
