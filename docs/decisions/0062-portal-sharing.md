# Share one live monitor through the desktop portal

Accepted · 2026-12-29 · [#48](https://github.com/ziacik/amelie-desktop/issues/48) · Extends [ADR 0055](0055-capture.md)

## Rationale

Browsers need a live stream with a revocable lifetime. A screenshot is a one-time clipboard selection. Keep the two lifetimes separate and give clients no general Wayland capture protocol.

## Consequences

- Only the installed desktop owns the [ScreenCast implementation](../../compositor/src/cast/portal.rs). Accept a new session only from the current unique owner of the [desktop portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.impl.portal.ScreenCast.html). Check the same sender, app ID, session path and operation order. Expire unfinished requests after 90 seconds. Never honor restore data or persist permission.
- Offer one monitor and a hidden cursor. The [chooser](../../src/cast.rs) and stop control are local overlays outside client content, including fullscreen. A deliberate click or Ctrl+Enter authorizes one live output. No screen data is read before consent. Lock, loss of the active seat, a display layout change, portal loss, cancellation or session closure invalidate the lease. Stop also works while waiting for the first viewer.
- A [worker](../../compositor/src/cast/pipewire.rs) owns a [PipeWire stream](https://docs.pipewire.org/video-src_8c-example.html) with no automatic connection. The portal gives the requester a restricted connection. The host's PipeWire policy still applies to applications that already have unrestricted access to the graph. The [small C adapter](../../compositor/src/cast/pipewire.c) owns all PipeWire objects and SPA buffers on that worker. Only the standalone build links libpipewire.
- Recheck the live output, rectangle and lock before every offscreen read. Allow one outstanding frame, up to 15 per second and 16 Mi pixels per frame. The first viewer has 12 seconds to attach. Give negotiation a two-second pause without delivering frames. The cost is GPU readback and copying. Never save a recording or send a frame to a provider.
- The [private integration test](../../scripts/test-cast.sh) covers the broker, refusal, cancellation, pixel isolation, a moving application and termination. Keep [installed acceptance](../../README.md#test-screen-sharing) separate.
