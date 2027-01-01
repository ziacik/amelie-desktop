# Guard the session when the system initiates sleep

Accepted · [#69](https://github.com/ziacik/amelie-desktop/issues/69) · Extends [ADR 0036](0036-session-lock.md) and [ADR 0061](0061-guarded-suspend.md). Supersedes the external sleep limitation of [ADR 0072](0072-suspend-button.md) and the status message list in [ADR 0075](0075-suspend-from-lock.md).

## Rationale

Closing a laptop or requesting sleep in another program can bypass both Amélie controls. Waiting until resume to hide a window risks exposing the previous frame. Only the system knows which lid, dock, key or idle event should actually cause sleep.

## Decision

- In the installed desktop a [worker](../../compositor/src/lock/suspend/external.rs) subscribes to [logind sleep notifications](https://www.freedesktop.org/software/systemd/man/latest/org.freedesktop.login1.html) and holds a [sleep delay inhibitor](https://systemd.io/INHIBITOR_LOCKS/). It checks the current state on connection, listens while acquiring the descriptor, re-arms after each wake and reconnects on service loss. It never requests sleep or changes lid policy.
- At preparation enter or reuse the compositor guard immediately. Withdraw application and lock input, cancel pending grants and keep an explicit request only if it was already sent. Never require a new panel action. The compositor acknowledges the current cycle as soon as every active scanout has completed a protected page flip for this guard, including an opaque clear while the locker starts. An inactive VT has no outputs to protect until it returns. A missing or failed output probe cannot acknowledge presentation.
- Drop the delay descriptor on acknowledgment, cancellation or service loss. Bound the wait to the smaller of five seconds and the system delay minus 100 ms, floored at zero. An already protected desktop can release the delay immediately. [Explicit commands](0061-guarded-suspend.md) retain their stronger requirement for a confirmed, responsive locker on every output before calling logind.
- Match wake to the current cycle. Rescan outputs and keep the guard through resume and locker replacement. On loss of the service retire the transition and leave the guard intact. A successful PAM result must identify the current keyboard focus by its enter serial over the private status socket. A queued unlock from before a quick sleep and wake cannot restore applications.

## Consequences

The system can proceed when a delay expires or policy denies it. A blocked compositor, unavailable login service, missed signal or direct kernel sleep can prevent protection in time. Keep diagnostics free of account and window details. Neither this integration nor the shell command can guarantee that another service will release its own delay early.

[Private logind tests](../../compositor/src/lock/suspend/external/tests.rs) check descriptor lifetime, refusal, timeout, service replacement and re-arming. [Virtual monitors with a private PAM stack](../../compositor/src/lock/tests.rs) check both shell commands, fallback pixels, stale authentication and recovery. Keep [real lid and wake checks](../../README.md#test-system-initiated-sleep) separate.
