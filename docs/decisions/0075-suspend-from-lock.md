# Offer suspend on an already locked desktop

Accepted · [#67](https://github.com/ziacik/amelie-desktop/issues/67) · Amends the cursor policy of [ADR 0036](0036-session-lock.md) and extends [ADR 0061](0061-guarded-suspend.md) and [ADR 0072](0072-suspend-button.md).

[ADR 0077](0077-system-sleep.md) adds the keyboard enter serial on successful authentication and handles external sleep.

## Rationale

Unlocking the desktop in order to put a laptop to sleep needlessly exposes windows. The session panel is inaccessible while locked. The compositor already owns a guarded suspend path, and the private lock client alone knows whether PAM is busy or a partially typed password remains in memory.

## Decision

Show one [local Iced button](../../src/suspend.rs) in the top right of each mapped lock screen. The owner selected a moon that reveals **Uspať** on hover or Tab. Keep its hit target stationary as the name opens to the left. Keep the clock and password centered. Prepare its images outside the compositor thread. The active seat can click the button or use Tab and Enter. Show only a compositor-owned pointer. Do not send clicks to any application or accept commands from the obscured panel.

On activation the [guard](../../compositor/src/lock/suspend/button.rs) withdraws keyboard focus. The [locker](../../session/video/src/bin/amelie-lock/input.rs) clears the password on focus loss and invalidates outstanding authentication. Its private datagram socket carries only readiness, busy state and the serial of an idle keyboard leave. Require the exact serial from this client before starting a new request. Keep the existing one-shot permit, current seat, live locker, protected output checks and noninteractive system policy.

## Consequences

Anyone at an active locked seat can request sleep, including after a previous wake-up. The action grants no access to the account. Failure keeps the lock and shows recovery guidance. Busy authentication, repeated input, disconnected clients and stale acknowledgments cannot issue a second request. Resume requires fresh authentication. Keep the independent system-initiated path in [#69](https://github.com/ziacik/amelie-desktop/issues/69).

The [integration test](../../compositor/src/lock/tests.rs) sends relative motion, absolute motion and clicks through the same Smithay input filter as the physical seat. It uses a private login service, PAM and three virtual monitors. [Physical checks](../../README.md#test-suspend-and-resume) still cover monitor changes across sleep.
