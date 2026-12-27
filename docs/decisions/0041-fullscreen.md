# Apply fullscreen when the client commits its configuration

Accepted · [#40](https://github.com/ziacik/amelie-desktop/issues/40) · Extends [ADR 0015](0015-geometry.md) and [ADR 0020](0020-outputs.md). Supersedes [ADR 0018](0018-layers.md) for panel priority during fullscreen.

## Rationale

Maximization uses the work area. A video needs the entire output, including the pixels normally reserved by the panel. Moving the window on the request can send clicks to a location where the client has yet to draw.

## Consequences

- The [xdg shell](../../compositor/src/shell.rs) answers fullscreen requests with the full size of the preferred live output, falling back to the window's current output. An unmapped window defaults to the pointer output. Change the scene on the commit that applies the acknowledged state.
- Keep the floating rectangle and placement. On exit restore the previous output if it still exists. An explicit desktop move changes the destination for restoration.
- The [scene](../../compositor/src/layers.rs) puts a frontmost fullscreen window above the panel on its output. Center smaller buffers and exclude the underlying windows and wallpaper from rendering and input. Focus and [session lock](0036-session-lock.md) retain priority.

Check [Firefox playback and F11](../../README.md#test-native-fullscreen) separately from the [native GTK test](../../scripts/fullscreen-probe.py).
