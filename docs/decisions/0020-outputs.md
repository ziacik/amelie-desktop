# Share output layout and hotplug handling across backends

Accepted · 2026-12-25 · [#18](https://github.com/ziacik/amelie-desktop/issues/18) · Supersedes the single-output assumptions in [ADR 0015](0015-geometry.md), [ADR 0018](0018-layers.md) and [ADR 0019](0019-standalone.md).

[ADR 0034](0034-wallpaper.md) supersedes layer transfer on disconnect for wallpaper surfaces.

## Rationale

Moving a window, unplugging a monitor and restoring a minimized window should use the same rules in a development window and a hardware session. A nested test can exercise these rules with real Wayland clients while physical displays are unavailable. Only hardware can verify connector detection, refresh changes, simultaneous scanout and recovery through GDM.

## Consequences

- Keep one [layout](../../compositor/src/outputs.rs) in connector order, left to right, top aligned at scale 1. Each output owns its work area, layers and clipping bounds. Windows retain their floating rectangle relative to that work area. Custom layouts, scaling and multiple GPUs remain open work.
- Route keyboard moves and cross-output drags through `MoveWindowToOutput`. Keep [handles](0010-action-handles.md) while an output moves or changes mode. Remove its Wayland global on disconnect and issue a new handle on reconnect.
- Move windows from a removed output to the first survivor, preserving minimization and placement. If no output remains, suspend focus and retain windows until a display returns. Transfer layers to the first remaining output or close them if none remain.
- Match connected outputs on the primary GPU to distinct [DRM controllers](../../compositor/src/standalone/monitors.rs). Prefer active assignments. Each scanout waits for its own page flip. Use an advertised mode at the preferred resolution. A refresh override applies to compatible outputs and requires at least one match at startup.
- Keep the [three-output preview](../../README.md#try-three-virtual-outputs) opt-in. The [hardware procedure](../../README.md#test-three-physical-monitors) remains a separate acceptance check.
