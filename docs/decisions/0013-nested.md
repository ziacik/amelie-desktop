# Run the nested compositor as a separate Wayland client

Accepted · 2026-12-24 · [#8](https://github.com/ziacik/amelie-desktop/issues/8) · [Smithay](0003-smithay.md)

## Rationale

We need to exercise a real Wayland server during development while the existing desktop remains usable. A separate executable lets the host manage its window and lifetime. The Iced preview and login session keep their current entry points.

## Consequences

- [amelie-compositor](../../compositor/src/main.rs) requires a Wayland host and EGL with OpenGL ES 3. Smithay uses Winit to present frames and calloop to dispatch window events, signals and client requests on one thread.
- Each process announces its own socket after submitting the first frame. Point individual clients at that socket. Keep the parent environment and session configuration intact.
- Closing the window, Ctrl+C and SIGTERM all release the socket through normal teardown. [Test this separately](../../README.md#run-the-nested-compositor) from hardware session startup.
