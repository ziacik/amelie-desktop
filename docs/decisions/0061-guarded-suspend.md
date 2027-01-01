# Request suspend only behind the confirmed session lock

Accepted · 2026-12-29 · [#23](https://github.com/ziacik/amelie-desktop/issues/23) · Extends [ADR 0036](0036-session-lock.md)

[ADR 0072](0072-suspend-button.md) supersedes the hardware opt-in in the first bullet. The lock and resume requirements still apply.

[ADR 0075](0075-suspend-from-lock.md) adds an explicit command on an already confirmed lock.

[ADR 0077](0077-system-sleep.md) handles system sleep notifications, including those from our own requests.

## Rationale

Starting a locker does not prove that the outputs are protected. A slow login service, a new connector or a replaced lock client can invalidate a pending request. A physical suspend cannot be part of a shared test runner.

## Consequences

- Keep **Uspať** behind an explicit hardware trial until [physical lock acceptance](../../README.md#test-the-screen-lock). The native desktop advertises it to its private panel. The preview, nested desktop and diagnostic cannot request it. This covers the panel command only.
- The [guard](../../compositor/src/lock/suspend.rs) immediately hides the desktop. Require the active seat, current live locker, completed protected page flips, mapped lock surfaces on all active outputs and the locker's private acknowledgment. Abort on startup failure, lost seat, retry or a 12-second deadline. A later client or delayed reply cannot revive a failed request.
- A [worker](../../compositor/src/lock/suspend/worker.rs) checks availability and subscribes to [logind sleep signals](https://www.freedesktop.org/software/systemd/man/258/org.freedesktop.login1.html) before accepting the single-use permit. Request suspend without interactive elevation. Do not retry. Keep authentication input out of the transition. A refusal or missing acknowledgment leaves the desktop locked and shows a local Slovak error even if the locker cannot draw.
- A matching resume signal requests a monitor rescan and full redraw. Only normal lock authentication restores the desktop. Use the private service, virtual outputs and synthetic PAM tests before the [physical trial](../../README.md#test-suspend-and-resume).
