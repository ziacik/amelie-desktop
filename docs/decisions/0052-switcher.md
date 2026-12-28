# Preview the selection until Alt is released

Accepted · [#28](https://github.com/ziacik/amelie-desktop/issues/28) · Supersedes immediate Alt+Tab activation in [ADR 0014](0014-stacking.md). Extends [ADR 0050](0050-controls.md).

## Rationale

Raising each candidate changes the keyboard recipient, clipboard focus and return order before the user chooses a window. An exclusive shell layer would also take keyboard focus. The [approved switcher](../design/surfaces/switcher.jpg) marks the proposed target while the current window remains active.

## Consequences

- [Smithay](../../compositor/src/switcher.rs) freezes eligible handles in activation order. Skip minimized windows and blocked parents. Fewer than two candidates need no switcher. Tab and Shift+Tab move just the index. Forward the Alt release to the original recipient, then consume the selection and dispatch one manual activation. Esc, a click, focus loss, lock, mapping changes and output reconfiguration cancel the selection.
- A worker draws the [Iced cards](../../src/switcher.rs) for up to three windows. Accept only the latest request for this chord. The compositor draws the sheet above fullscreen windows on the original output, below the pointer and outside hit testing. It scales the current surface trees directly into the cards. The worker receives no window pixels. The desktop uses a dim backdrop without blur.
- Unknown app IDs and apps listed in `AMELIE_PRIVATE_APPS` get titles only. App IDs are client supplied. This preference cannot identify private tabs or enforce content protection. Lock always excludes the entire desktop scene.
- The [panel channel](../../compositor/src/focus.rs) carries a bounded active title alongside layout changes. The panel omits it when space is tight or feedback takes priority. The preview never supplies this title. Check the [installed session](../../README.md#test-the-window-switcher) separately from the synthetic render.
