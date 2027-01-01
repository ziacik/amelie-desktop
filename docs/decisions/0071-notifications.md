# Show desktop notifications without taking keyboard focus

Accepted · [#51](https://github.com/ziacik/amelie-desktop/issues/51) · Uses the [approved reminder](../design/surfaces/README.md) and extends [monitor sharing](0062-portal-sharing.md).

[ADR 0076](0076-notification-hover.md) amends the dismissal timer while the pointer is over a card.

## Rationale

A reminder can arrive while the user is typing or sharing a monitor. Opening a regular window would disturb keyboard input. Rendering it into the shared scene could disclose a message. The application already knows what its actions mean.

## Decision

Only the installed desktop requests the [Desktop Notifications](https://specifications.freedesktop.org/notification/latest-single/) session bus name, without replacing an existing service or waiting in line. The [bus worker](../../compositor/src/notifications/bus.rs) advertises plain text bodies and actions. Bound the text, strip control characters and directional overrides and ignore supplied images and markup. Application names are sender-provided labels.

Keep up to 64 [entries](../../compositor/src/notifications/queue.rs) in memory. Show the newest available one at the top right of the active monitor. A replacement keeps its ID. Only the original unique D-Bus sender can replace or withdraw it. An explicit five-minute snooze also survives replacement. Each change of content or selected action invalidates clicks on the previous render.

[Render](../../compositor/src/notifications.rs) the [Iced card](../../src/notification.rs) on a worker and include it only in the display pass. Preserve the keyboard target. Defer presentation while the session is inactive, locked, handling protected prompts, choosing a capture, switching windows or using Focus. Begin expiry on presentation. A zero timeout stays until closed. Default low and normal timeouts are five and eight seconds. Critical messages with the default timeout stay visible until handled.

Show **Otvoriť** only for an offered default action. Allow up to eight distinct actions. The counter cycles through them. A matching press and release on a visible button can return its opaque key only to the original connection. Send the close reason separately. A resident message stays up after an action. No text, action key or icon is interpreted as a path or command.

## Consequences

- Pending messages and snoozes end with the desktop session. A sender that disconnects can no longer receive an action. Separate short-lived command invocations cannot replace one another's messages.
- The compositor never waits on the bus or text rendering. Requests are bounded and can be rejected when the queue is full.
- Built-in cards stay out of screenshots and shared monitor frames. An application can still draw sensitive content inside its own window.
- The [private trial](../../scripts/test-notifications.sh) exercises competing senders, libnotify, GTK input, actual display and capture pixels, lock isolation and timeouts. Queue tests advance a monotonic clock for the full snooze interval.
