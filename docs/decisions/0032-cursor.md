# Render the Wayland pointer above the desktop

Accepted · [#21](https://github.com/ziacik/amelie-desktop/issues/21) · Extends [ADR 0020](0020-outputs.md)

## Rationale

The pointer belongs to the seat. A text editor can request a shape, supply its own image with a hotspot or hide the pointer. Drawing a fixed crosshair obscures that feedback. A single global image can straddle monitors even though each scanout has a separate frame.

## Consequences

- Smithay checks pointer focus and serials for `wl_pointer.set_cursor` and `wp_cursor_shape_device_v1.set_shape`. Use the latest accepted image. Super drags temporarily show a closed hand or diagonal resize cursor. Restore the arrow on pointer leave or cursor surface destruction.
- The [standalone renderer](../../compositor/src/cursor.rs) reads local Xcursor files at the closest nominal size to `XCURSOR_SIZE` (default 24). Try `XCURSOR_THEME`, the system default and finally a built-in outlined arrow. Cache the first frame of each named shape. Missing shapes use the arrow. This requires no display server beyond Wayland.
- Draw the cursor after the snap preview. Subtract the hotspot and output origin, then clip to each frame. Full redraws clear the old image. Send frame callbacks for client cursor surfaces on the output containing the hotspot. Client animations can advance independently of pointer motion.
- In the nested window Winit displays named shapes. Hide the host pointer for hidden cursors and client images. The [pixel tests](../../compositor/src/cursor/tests.rs) exercise standalone drawing offscreen. Verify physical scanout with the [installed session procedure](../../README.md#test-the-pointer).
