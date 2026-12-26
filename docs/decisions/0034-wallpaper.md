# Keep wallpaper playback outside Smithay

Accepted · [#27](https://github.com/ziacik/amelie-desktop/issues/27) · Amends [ADR 0020](0020-outputs.md) and [ADR 0033](0033-login-menu.md)

[ADR 0036](0036-session-lock.md) updates the installed session’s lock and wallpaper behavior.

[ADR 0037](0037-wallpaper-gpu.md) updates the video acceleration and fallback policy.

## Rationale

The existing local selection, libmpv player and still client already work offline. A decoder error should leave applications usable. Moving a disconnected monitor’s background onto another monitor would duplicate its player and could obscure the surviving background.

## Consequences

- Start the [supervisor](../../session/wallpaper) alongside the installed panel. Give its players a per-session layer namespace. Closing the compositor’s pipe stops the supervisor and its player. The console trial and nested preview leave the user’s selection alone.
- Accept one background per explicitly requested output. Configure it to the full output size, draw it last in front-to-back order and exclude it from input and reserved space. Close it on disconnect. The player creates a new surface when a monitor returns.
- The [video client](../../session/video/src/main.rs) uses one decoder per output. A missed frame callback pauses that output after two seconds. Decode cost can grow with monitor count. Check physical playback and resume using the [hardware procedure](../../README.md#test-the-wallpaper).
- Fall back to the selected still and then the bundled image. The [installer](../../scripts/standalone-session.sh) retains a compatibility link at `/usr/local/lib/amelie-desktop/amelie-video` for the existing ai-wallpaper backend check. Only the current Amélie session appears in GDM.
