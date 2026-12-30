# Open Settings as a native application and verify audio changes

Accepted · [#49](https://github.com/ziacik/amelie-desktop/issues/49) · Extends [ADR 0030](0030-audio.md), [ADR 0050](0050-controls.md) and [ADR 0060](0060-app-launch.md)

## Rationale

The [approved desktop](../design/surfaces/README.md) shows a window, two separate indicators for keyboard focus and the selected output, and a short volume display. A normal window can use the existing placement, switcher, capture and focus rules. Keyboard input must keep going to the app when a hardware key changes volume.

## Decisions

- Install [a desktop file](../../session/org.amelie.Settings.desktop) visible in Amélie. The panel and Focus use the [shared launch path](../../src/catalog/actions.rs) with the current XDG catalog. Respect a hidden or missing entry. Smithay uses the app ID as a hint to start the window centered at up to 840 × 540 in the usable area. The ID grants no special role. The window remains movable and resizable.
- Use the [shared controls](../../src/controls.rs). Resolve navigation in [Settings](../../src/settings.rs) against the latest focus so that two keys arriving before the next frame keep their order. A check stays with the observed default. A slider previews the pending value, while mute switches show only a confirmed state.
- Read PipeWire nodes and WirePlumber defaults on a worker while the window is open. Refresh the current page every 800 ms when idle and after a write. Identify an endpoint by its ID, serial and direction. Recheck the target before each write and verify the resulting selection, volume or mute state. Serialize writes and combine consecutive positions from one slider. Discard stale edits on device changes. Bound each [audio command](../../src/audio.rs) with the same timeout as the hardware keys.
- The panel keeps its output status and passes a [fixed audio value](../../src/volume.rs) through the private socket. Uppercase ASCII remains reserved for panel commands. A worker renders the newest value. The [compositor](../../compositor/src/volume.rs) shows it for 1.4 seconds on the active display, outside input, screenshots and screen sharing. Suppress it during lock and protected prompts. This replaces the in-panel audio notice from ADR 0030 in the installed session.

## Consequences

Changing the default asks the policy manager to pick a device. Individual applications can keep an explicit route. A process per query adds work while Settings is open. The read and write are separate commands, so a hotplug race can still cause an unconfirmed change. A missing service or device leaves the window available for retry. The [private test](../../scripts/test-audio.sh) uses virtual nodes. The [physical check](../../README.md#check-sound-settings) requires a connected second device.
