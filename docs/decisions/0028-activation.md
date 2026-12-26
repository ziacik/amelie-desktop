# Publish the installed desktop socket before application activation

Superseded by [ADR 0038](0038-activation-desktop.md) · [#35](https://github.com/ziacik/amelie-desktop/issues/35) · Extends [ADR 0024](0024-smithay-session.md)

## Rationale

Focus launches desktop entries through GIO. A D-Bus or systemd activated process can inherit a missing display or a socket from an earlier login even when the launcher has the correct environment.

## Consequences

- After binding the socket and before starting the panel, the Smithay desktop publishes only `WAYLAND_DISPLAY` through `dbus-update-activation-environment --systemd`. Nested sessions and the terminal trial leave activation alone. A failed update is reported and direct clients remain usable.
- On orderly exit, check the user manager value before clearing the D-Bus value and unsetting the systemd variable. This is best effort. The two services have no atomic ownership check. A crash can skip cleanup, so every desktop login publishes its own socket.
