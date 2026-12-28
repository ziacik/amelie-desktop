# Route control keys by focus

Accepted · [#16](https://github.com/ziacik/amelie-desktop/issues/16) · Extends [ADR 0005](0005-iced.md) and [ADR 0049](0049-gallery.md).

## Rationale

The [settings reference](../design/surfaces/README.md#desktop) distinguishes the current output, the row under the pointer and the keyboard target. Iced 0.14 handles Up and Down over a slider even while a person is browsing a different control. A surface also needs to decide whether Tab advances to another control or attaches a window group in Focus.

## Consequences

- The surface owns the current target and tab order. The [shared controls](../../src/controls.rs) send the same messages for keyboard and pointer actions. Their [event handler](../../src/controls/binding.rs) routes keys by focus and blocks disabled input. Iced retains native editing, pointer activation and dragging.
- Keep a menu in one tab stop. Browsing moves the outline. Activation commits the choice. Give disabled controls a visible explanation and skip them in both directions.
- Replace the form while the confirmation dialog is open. Start on cancel, cycle within the dialog and restore focus to the opener after either outcome.
- The [sound example](../../src/gallery/sound.rs) exercises these rules offline. Its profile lasts only for the current page. The installed surfaces adopt the controls in [#17](https://github.com/ziacik/amelie-desktop/issues/17).
