# Give Focus temporary keyboard priority

Accepted · 2026-12-25 · [#12](https://github.com/ziacik/amelie-desktop/issues/12) · Supersedes the keyboard rule in [ADR 0014](0014-stacking.md) while an exclusive layer is mapped.

The single-output limitation is superseded by [ADR 0020](0020-outputs.md).

[ADR 0041](0041-fullscreen.md) supersedes panel priority on an output with a frontmost fullscreen window.

## Rationale

The panel needs permanent space without taking keyboard input. Focus must cover the output without moving windows. Putting either surface into the application stack would let Alt+Tab raise a window above it.

## Consequences

- The [nested compositor](../../compositor/src/layers.rs) maps top and overlay surfaces on its single output after their first buffer. Smithay supplies the remaining work area for floating geometry, maximization and snapping.
- Draw and hit-test overlays before top surfaces and application windows. A mapped exclusive layer receives keys, including Escape. Losing host focus still clears the seat.
- Block application activation while the overlay owns the keyboard. On dismissal or disconnect, derive focus from the live stack so a closed window cannot receive input.
- The nested socket is for trusted test clients. Layer-shell permits exclusive keyboard input. Revisit access control and output selection before standalone deployment.
