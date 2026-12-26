# Test Smithay in a separate single-monitor session

Accepted · 2026-12-25 · [#18](https://github.com/ziacik/amelie-desktop/issues/18) · Extends [ADR 0013](0013-nested.md)

The single-output limitation is superseded by [ADR 0020](0020-outputs.md). The separate test login is superseded by [ADR 0033](0033-login-menu.md).

## Rationale

The nested compositor can test window placement and focus. Only a separate login can exercise seat ownership, physical input and scanout. Testing that boundary before provider and visual work lets us keep the first session small and retain the existing fallback.

## Consequences

- Keep Winit as the default. The [hardware backend](../../compositor/src/standalone.rs) requires the Cargo feature and an explicit command-line switch. Use libseat for device access, libinput for events and DRM/KMS with GBM and GLES for presentation. Share the server, window stack, renderer and input policy.
- Refuse ambiguous output selection on the primary GPU. Use a reported mode at the preferred resolution, publish its actual refresh rate and allow one outstanding page flip. Multiple outputs, hotplug and output migration need further work.
- Use separate installation paths. Start a terminal after the first page flip. Its lifetime bounds the test session. Provide an emergency exit and timeouts for failed startup and missing keyboard input.
- Only use trusted test clients. This session has no lock screen. Verify login, input, logout and fallback on hardware using the [test procedure](../../README.md#test-smithay-on-one-monitor) before expanding the trial. Keep the existing desktop available.
