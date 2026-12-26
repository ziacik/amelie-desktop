# Ship one Amélie login session

Accepted · [#18](https://github.com/ziacik/amelie-desktop/issues/18) · Supersedes the transition rules in [ADR 0003](0003-smithay.md), [ADR 0019](0019-standalone.md) and [ADR 0024](0024-smithay-session.md)

[ADR 0034](0034-wallpaper.md) updates the installation policy for wallpaper helpers.

[ADR 0036](0036-session-lock.md) updates the installed session’s lock and wallpaper behavior.

## Rationale

The owner chose Smithay as the only compositor for Amélie. Maintaining another desktop duplicates input, output and session policy. Multiple similar login choices also make it easy to start a terminal trial by mistake.

## Consequences

- Register [Amélie](../../session/amelie.desktop) with the stable ID `amelie`. The [installer](../../scripts/standalone-session.sh) replaces the old registrations and removes files from the retired installations. It leaves other desktops alone.
- Keep the nested compositor and the [console diagnostic](../../README.md#test-smithay-on-one-monitor) for testing. Neither needs a login entry.
- Use the panel channel for logout. Remove the older window, session and shortcut helpers. Native Wayland client tests remain available for future wallpaper and lock integration.
- The previous session is no longer a fallback. Screen lock and safe suspend still need implementation and physical validation. Keep an independent desktop available during testing.
