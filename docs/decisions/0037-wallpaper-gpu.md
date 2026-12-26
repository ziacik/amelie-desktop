# Require accelerated video in the installed session

Accepted · [#27](https://github.com/ziacik/amelie-desktop/issues/27) · Amends [ADR 0034](0034-wallpaper.md) and [ADR 0036](0036-session-lock.md)

## Rationale

The compositor used GBM for scanout but offered clients only shared memory. On Intel Iris Xe, Wayland EGL selected llvmpipe for every output. That moved rendering and decoding to the CPU even with libmpv configured for automatic hardware decoding.

## Consequences

- The [standalone compositor](../../compositor/src/standalone/buffers.rs) advertises Linux DMA-BUF feedback for the active DRM device. It validates client buffers using the same GLES renderer that draws the scene. All clients can use this protocol. Shared memory stays available.
- The installed wallpaper and lock clients request GPU playback. If the [player](../../session/video/src/player.rs) detects a software renderer or libmpv reports software decoding, the desktop falls back to a still and the locker retains its opaque background and prompt. Some codecs will therefore display a still on some machines.
- Keep software playback available for headless tests. Exercise real hardware separately with the [wallpaper test](../../README.md#test-the-wallpaper). Decoding remains per output.
