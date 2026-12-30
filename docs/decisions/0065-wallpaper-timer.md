# Wait for a desktop before a scheduled wallpaper change

Accepted · 2026-12-30 · [#56](https://github.com/ziacik/amelie-desktop/issues/56) · Extends [ADR 0038](0038-activation-desktop.md)

## Rationale

A [calendar timer](https://www.freedesktop.org/software/systemd/man/latest/systemd.timer.html) can catch up immediately after wake. A persistent timer can also catch up at startup. Neither event guarantees a graphical login. In the reported failure the user manager had been running for days. Its daily trigger coincided with wake and preceded the first Wayland login by five seconds. The journal did not retain the failed process environment. A later service saw both desktop identifiers and the Amélie socket without an AMELIE_SESSION override. Ordering the service after a target that remains inactive in Amélie does not defer the request.

## Consequences

- Keep the session publisher and the generator's backend detection intact. An [optional drop-in](../../session/ai-wallpaper.service.d/30-amelie.conf) adds an [ExecCondition](https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html) to an existing user service. It only waits when systemd supplies [TRIGGER_UNIT](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html) for the daily timer. Manual runs and other triggers keep their existing behavior.
- Read a fresh manager snapshot on each attempt. Check a user-owned Wayland socket and matching desktop markers. Accept the other supported Wayland desktops on their own sockets. Never invent an Amélie identity, execute environment values or log the full environment.
- Let systemd start the original command once when ready. Stop waiting at the next local date. The drop-in neither retries a paid operation nor creates a timer. The [supervisor](../../session/wallpaper) continues to consume local selections independently.
- Verify a delayed login, stale identifiers, a missed day and playback on private outputs. Use the [installed check](../../README.md#check-the-daily-wallpaper) to distinguish a synthetic restore from the next natural trigger.
