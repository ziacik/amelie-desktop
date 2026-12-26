# Give the Smithay desktop its own GDM entry

Accepted · [#18](https://github.com/ziacik/amelie-desktop/issues/18) · Extends [ADR 0019](0019-standalone.md) and [ADR 0023](0023-focus-codex.md)

The GDM label, session ID and retention of older menu entries are superseded by [ADR 0033](0033-login-menu.md).

[ADR 0036](0036-session-lock.md) updates the installed session’s lock and wallpaper behavior.

## Rationale

The owner wants to use the real desktop with Firefox and Focus while retaining the terminal-based hardware trial and previous desktop. A daily session must outlive individual applications and idle periods. A separate install path allows independent upgrades and rollback.

## Consequences

- [Amélie](../../README.md#sign-in-to-amelie) uses the hardware backend with an Iced panel. Only the terminal trial exits on terminal close or after a minute without keyboard input. Both keep startup and emergency exits.
- The compositor launches the panel and Focus. It checks Wayland peer PIDs for top and overlay layers. The panel has a private channel for opening Focus and confirming logout. Focus uses a different channel restricted to Firefox proposals. Launched applications do not inherit that channel on standard input.
- [Super release](0025-super.md) and the panel open the same launcher. Codex remains optional and each request requires review. The previous desktop's window and session helpers are excluded.
- This adds a login option without changing the default or establishing hardware parity. Screen locking and safe suspend are still missing. Save work before logout. Keep the existing fallback until the hardware and security checks pass.
