# Publish the desktop identity with the Wayland socket

Accepted · [#27](https://github.com/ziacik/amelie-desktop/issues/27) · Supersedes [ADR 0028](0028-activation.md)

## Rationale

User services can inherit GNOME desktop identifiers from a previous login even when the Wayland socket points to Amélie. This sends animated wallpaper generation to the wrong backend.

## Consequences

The installed desktop publishes `WAYLAND_DISPLAY`, `XDG_CURRENT_DESKTOP=Amelie` and `XDG_SESSION_DESKTOP=amelie` to D-Bus and user systemd before launching the panel. Nested sessions and terminal trials leave activation alone. Direct clients remain usable if publication fails.

On orderly exit, clear the D-Bus values and unset the systemd variables only while the manager still names this socket. Preserve desktop values that have changed. This check is best effort across the two services. Each login republishes all three values in case a previous session crashed.
