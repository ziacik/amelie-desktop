# Hide the application stack with Super+D

Accepted · [#26](https://github.com/ziacik/amelie-desktop/issues/26) · Amends [ADR 0014](0014-stacking.md)

## Rationale

Minimizing every window would mix temporary hiding with the user's own minimized windows. A saved copy of the stack could contain closed windows or disconnected outputs. Keeping the live stack lets the existing [output rules](0020-outputs.md) keep windows reachable.

## Consequences

- Super+D toggles one visibility flag across outputs. The [visible window iterator](../../compositor/src/shell.rs) becomes empty for drawing, frame callbacks, hit testing, Alt+Tab and keyboard focus. The [panel and Focus](0018-layers.md) and [wallpaper](0034-wallpaper.md) keep their own layers.
- Consume D through release. The chord cancels the [Super tap](0025-super.md). Leave exclusive layers and active grabs in control until they finish.
- The second press restores the top surviving unminimized window and recomputes pointer focus at the current position. Closing windows or losing an output keeps Show Desktop active. Mapping a new window or explicitly activating one ends it so the user can interact with the target immediately.
