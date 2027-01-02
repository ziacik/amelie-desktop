# Match app icons to the active Amélie surface

Accepted · [#75](https://github.com/ziacik/amelie-desktop/issues/75) · Extends [ADR 0051](0051-focus-grid.md)

## Rationale

An application can ship generic artwork in hicolor while the local icon theme supplies a more recognizable icon. Focus showed a penguin for Teams even with Papirus installed. Icon contrast also depends on the background behind the icon.

## Decision

Resolve names in the [shared icon renderer](../../src/ui.rs) with Papirus-Dark on dark Iced surfaces and Papirus-Light on light ones. Pass the surface's own theme each time. The lookup cache includes the theme, so returning to an earlier appearance can reuse its match. Keep explicit file paths and the icon loader's inheritance and hicolor lookup. If no usable image is found, show the existing letter tile.

## Consequences

The current dark shell uses Papirus-Dark immediately. Papirus stays optional. Lookup uses local files without consulting GNOME or introducing an appearance setting. [Isolated tests](../../src/ui/icon_tests.rs) switch between distinct images. An [optional rendering test](../../src/snapshot/icons.rs) compares the actual named Teams icon with its Papirus file in the same Focus grid.
