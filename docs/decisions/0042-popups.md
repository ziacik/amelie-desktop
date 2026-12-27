# Keep native popups with their parent window

Accepted · [#41](https://github.com/ziacik/amelie-desktop/issues/41) · Extends [ADR 0014](0014-stacking.md) and [ADR 0020](0020-outputs.md). Supersedes the keyboard rule in ADR 0014 during an explicit popup grab.

## Rationale

Firefox extension panels and context menus use temporary Wayland surfaces. They need a place above the browser and pointer input at that same location. GTK menus can also request an explicit grab and open another menu from it. Giving every popup keyboard focus would take typing away from applications that handle their own panels.

## Consequences

- Track `xdg_popup` trees with [Smithay](../../compositor/src/popups.rs). Keep the toplevel as the only window in the stack and action list. Drawing, frame callbacks and hit testing use the same front-to-back order, including nested popups and client decoration offsets.
- Apply the client's allowed adjustments within the owning work area, or the whole output in fullscreen. Answer reposition requests with their token. Use the new location after the client acknowledges and commits the configure.
- Check grab requests against the seat, recent input and the focused parent. The top grabbing menu gets the keyboard while its toplevel remains activated. Escape goes to the client. An outside press dismisses the grab. Losing the parent removes its tree, and Focus and session lock retain priority.

See the [protocol regression](../../compositor/src/tests/native.rs) and [installed Firefox checks](../../README.md#test-native-popups).
