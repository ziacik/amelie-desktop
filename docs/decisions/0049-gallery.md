# Isolate gallery snapshots from the running desktop

Accepted · [#15](https://github.com/ziacik/amelie-desktop/issues/15) · Extends [ADR 0005](0005-iced.md).

## Rationale

The preview reads the clock, application catalogue and icon theme. Its pixels vary across machines. Reviewing the [visual system](../../DESIGN.md) requires stable text metrics, wallpaper, accent and selection. A separate gallery also lets us try a live palette without opening applications.

## Consequences

- Keep [tokens](../../src/theme.rs) in the shared Rust library. Check the chroma-weighted wallpaper sample before using it. Accent text must reach 4.5:1 on every supported fill, including the button label against the accent. This also covers the 3:1 outline minimum. Return to mint immediately on a failed check. Skip any unreadable intermediate color.
- Read `AMELIE_REDUCED_MOTION=1` at process startup. Suppress transitions without delaying input. The gallery can toggle this locally.
- Render the [same sample components](../../src/gallery.rs) with embedded [Adwaita Sans](../../assets/fonts/README.md), bundled SVGs, Montmartre, a fixed clock, mint and settled selection. Apply scale once at the tiny-skia screenshot boundary. Exercise the no-blur fallback. Keep the rim in the interactive window and reserve the shadow for full scene captures because tiny-skia 0.14 can paint a shadow outside the updated region.
- Compare both selection states against the [reference fills and outlines](../../DESIGN.md#design-checks). Repeat PNG export with an empty font configuration and a different time zone. CI publishes the results separately from the live preview. The installed carousel and panel migrate in [#17](https://github.com/ziacik/amelie-desktop/issues/17).
