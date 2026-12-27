# Switch US and Slovak QWERTY on the seat

Accepted · [#47](https://github.com/ziacik/amelie-desktop/issues/47) · Extends [ADR 0025](0025-super.md) and [ADR 0036](0036-session-lock.md).

## Rationale

The focused application and Focus need the same keyboard layout. A single XKB keymap lets Smithay broadcast the active group without replacing the keyboard or restarting clients.

## Consequences

Start with US. [Super+Space](../../compositor/src/input.rs) cycles US and Slovak QWERTY once per press. Send the actual group index to the panel on launch, change and unlock through the existing nonblocking session channel. Keep the desktop group across window changes. Use US for password entry and restore the saved group after authentication. [Check both layouts](../../README.md#test-slovak-input) in the installed session.
