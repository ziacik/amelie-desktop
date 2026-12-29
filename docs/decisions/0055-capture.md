# Offer a manually captured PNG on the Wayland seat

Accepted · [#25](https://github.com/ziacik/amelie-desktop/issues/25) · Implements [ADR 0054](0054-screenshots.md). Supersedes the no-content rule in [ADR 0031](0031-clipboard.md) for the current screenshot only.

## Rationale

Smithay already knows which surfaces belong to each output and which client has keyboard focus. Rendering the chosen area into a separate target keeps the selector, pointer and previous notification out of the result. A compositor-owned offer stays pasteable after the selector closes. Ordinary clients need no screen-reading protocol or filesystem access.

## Consequences

- Print requests the entire desktop. Shift+Print starts on the pointer's output. The [picker](../../compositor/src/screenshot/picker.rs) consumes its own input. Window mode tracks one live window ID, draws its committed root and subsurfaces above overlapping windows and leaves activation unchanged.
- The [renderer](../../compositor/src/screenshot/render.rs) reads the current scene at confirmation, at the desktop's current 1× scale. GPU readback runs on the render thread in tiles up to 4096 × 4096. Limit the result to 64 × 1024 × 1024 pixels and one encoding job at a time. The bounding rectangle uses the desktop clear color below shorter displays.
- A [worker](../../compositor/src/screenshot/worker.rs) renders the Iced controls and encodes the PNG. The [seat](../../compositor/src/screenshot.rs) publishes image/png only after encoding succeeds. A newer client selection, lock, host focus loss or output reconfiguration invalidates pending work. Esc leaves the previous selection intact.
- Only the current screenshot is retained for paste. Old offers hold weak references. Bound paste transfers to four concurrent writers and a ten-second pipe deadline. Decline requests while locked. Keep the existing clipboard across unlock. Never send the image to a provider, save a history or expose an agent action.
- Verify [composed pixels and native GTK paste](../../compositor/src/screenshot/tests.rs) independently of the [physical display checks](../../README.md#test-screenshots).
