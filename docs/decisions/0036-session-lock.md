# Keep the desktop locked across locker restarts

Accepted · [#22](https://github.com/ziacik/amelie-desktop/issues/22) · Amends [ADR 0024](0024-smithay-session.md), [ADR 0033](0033-login-menu.md) and [ADR 0034](0034-wallpaper.md)

[ADR 0037](0037-wallpaper-gpu.md) updates the video acceleration and fallback policy.

[ADR 0061](0061-guarded-suspend.md) adds a suspend path after the lock barrier. [ADR 0072](0072-suspend-button.md) makes the panel command available by default.

[ADR 0075](0075-suspend-from-lock.md) permits a compositor-owned pointer for the locked suspend action. Application cursors remain hidden.

[ADR 0077](0077-system-sleep.md) also enters this guard for system sleep and binds authentication to current keyboard focus.

## Rationale

The owner wants the same animated wallpaper on the lock screen as on the desktop. An overlay over the normal scene could expose windows on startup, output changes or a client crash. The existing [Amélie Lock](../../session/video/src/bin/amelie-lock/main.rs) can draw its own opaque background, play video and authenticate through PAM independently of the compositor.

## Consequences

- Super+L and the private panel command enter the same [compositor guard](../../compositor/src/lock.rs) immediately. Cancel Focus and pending approvals. Remove desktop input, clipboard focus, cursor, ordinary surfaces and their frame callbacks. Ordinary clients receive neither a capture protocol nor the session lock manager.
- Pass a private Wayland connection to the installed locker. Follow [ext-session-lock-v1](https://wayland.app/protocols/ext-session-lock-v1). Acknowledge the request only after every active scanout has presented an opaque clear or lock frame for this client. A queued frame, a missing output or a flip from an earlier client cannot satisfy the check. New outputs start cleared. Deliver keyboard input only to a mapped lock surface after confirmation.
- The lock client reads the active local selection at startup. The video starts from the beginning and loops behind the Slovak clock and password prompt. Missing media or decoder failure leaves the still or bundled image. The desktop player stops receiving frame callbacks and pauses after its existing timeout. The two players can briefly overlap in memory.
- Only a confirmed locker can release the guard after [PAM authentication and account checks](../../session/video/src/bin/amelie-lock/auth.rs). Retry once on startup failure, timeout or disconnect. Keep the opaque clear after repeated failure and allow Super+L to retry. Document [recovery and physical checks](../../README.md#test-the-screen-lock).
- The console diagnostic and nested preview cannot lock the host. Physical validation and [suspend ordering](https://github.com/ziacik/amelie-desktop/issues/23) remain separate.
