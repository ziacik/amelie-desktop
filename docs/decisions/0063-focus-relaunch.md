# Restore a reused window after a manual launch

Accepted · 2026-12-30 · [#55](https://github.com/ziacik/amelie-desktop/issues/55) · Extends [ADR 0053](0053-focus-search.md) and [ADR 0060](0060-app-launch.md)

## Rationale

In an isolated session, opening Files through GIO sent `org.freedesktop.Application.Activate` with empty platform data. On the second launch Nautilus kept its single existing Wayland toplevel. No new mapping or focus request reached Smithay, so the minimized window stayed hidden. A window card already names the exact window to raise. An app entry needs extra checks before it can do the same.

## Consequences

- Keep the user's app selection while waiting for the first window list. The [shared launch path](../../src/catalog/actions.rs) resolves a visible desktop file ID again, including for an advertised new-window action. GIO still handles normal launches.
- Only a successful manual open of a D-Bus activatable app can request a restore. Require one exact Wayland app ID matching the desktop ID without its final suffix. Resolve the service owner's process on the session bus with a bounded wait. Missing information leaves the accepted launch alone.
- While the original Focus owns input, [Smithay](../../compositor/src/focus/preview.rs) checks the original handle, live app ID, uniqueness, minimized state, modal target and Wayland process credentials. Restore, raise and focus through the same action as a card. Multiple windows, mismatched processes, Ctrl+N, approved provider launches and launches outside Focus do not receive this additional activation.
- No general activation protocol or permission for an application to claim focus follows from this rule. [#45](https://github.com/ziacik/amelie-desktop/issues/45) stays paused. The [isolated Nautilus test](../../scripts/test-nautilus.sh) exercises both paths and checks keyboard input.
