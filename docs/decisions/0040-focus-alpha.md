# Prefer an alpha channel for Focus

Accepted · [#27](https://github.com/ziacik/amelie-desktop/issues/27) · Extends [ADR 0039](0039-focus-wallpaper.md)

[ADR 0051](0051-focus-grid.md) supersedes the renderer choice for the panel.

## Rationale

Focus covers the output. The tiny-skia backend presents through softbuffer using Wayland XRGB, so transparent pixels in the Iced view can hide the entire wallpaper. Checking the order of surfaces cannot detect this.

## Consequences

The [shell launcher](../../compositor/src/focus.rs) tries wgpu first for Focus. Keep tiny-skia for the opaque panel and as a fallback if wgpu fails to initialize. On that fallback the wallpaper can still be obscured, but the launcher remains usable.

The [GPU test](../../compositor/src/wallpaper/tests.rs) opens Focus with Super and checks alternating video colors in the composed framebuffer after the opening animation. See the [wallpaper procedure](../../README.md#test-the-wallpaper).
