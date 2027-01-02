# Place favorites directly in Focus

Accepted · [#74](https://github.com/ziacik/amelie-desktop/issues/74) · Supersedes the interaction in [ADR 0074](0074-focus-pins.md)

## Rationale

Moving over the grid could expose two small pin buttons, one on the keyboard selection and another on the hovered app. Appending a favorite also gave no way to choose its position.

## Decision

Keep the grid and search results clear. A secondary click addresses that app, independently of the keyboard outline. Menu or Shift+F10 addresses the selected application. Name the app in the menu and offer one action. Enter accepts and Escape or clicking outside dismisses it. Retire Ctrl+P and the corner and inline controls. Window cards keep their own actions.

A [grid gesture](../../src/ui/focus/pins.rs) owns its release. Preserve ordered motion events when a layer-shell batch supplies only the final cursor position. After six logical pixels of travel the gesture becomes a drag. Show its icon and mark the destination gap, including an empty header or the visible part of a wrapped row. Keep the source in place and provide a compact target when the favorites scroll out of reach. Escape or releasing outside a target discards the gesture. A drag cannot turn back into a launch.

Both paths use the existing [persistence checks](../../src/catalog/home.rs). Moving a favorite first frees its old slot, so a full selection can be reordered without removing anything. Preserve the previous selection on save failure and keep preview edits in memory.

## Consequences

The [geometry used for the line](../../src/pins.rs) also determines the saved position. Cover it at both scales in [rendered tests](../../src/snapshot/pins.rs) and cover batched input, real saves, reopening and launch isolation on a [private display](../../compositor/src/focus/tests/pins.rs). See the [usage checks](../../README.md#check-focus-favorites).
