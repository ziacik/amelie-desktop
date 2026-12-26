# Show the live wallpaper behind Focus

Accepted · [#27](https://github.com/ziacik/amelie-desktop/issues/27) · Extends [ADR 0034](0034-wallpaper.md) and [ADR 0018](0018-layers.md)

## Rationale

A maximized window covers the wallpaper even through a translucent launcher. Smithay can reveal the existing background without restarting video playback or changing window placement.

## Consequences

While Focus owns the keyboard on an output with a wallpaper, omit that output’s application windows from the scene and pointer hit testing. Keep the panel, wallpaper frame callbacks and window discovery active. Other displays retain their windows. Dismissing Focus reveals the current stack unless [Show Desktop](0035-show-desktop.md) is still active.

Check the result with the [wallpaper procedure](../../README.md#test-the-wallpaper).
