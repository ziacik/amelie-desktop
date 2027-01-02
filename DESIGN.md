# Amélie visual system

[Approved Focus direction](docs/design/context/README.md) · [Decision](docs/decisions/0009-focus.md) · [Earlier explorations](docs/design/README.md) · [#4](https://github.com/ziacik/amelie-desktop/issues/4)

The owner selected D2 with one field for search, actions and questions. These implementation values follow the approved stills. Motion and responsive behavior are initial specifications for the gallery. Use logical pixels and scale once at the output boundary.

## Layout

- Base spacing 4. Use 8 between related items, 16 inside controls, 24 around groups and 32 for main text insets. Dividers are 1.
- Center the 1020 × 52 panel 17 from the top. Radius 26. Reduce width to leave at least 16 per side.
- At 1920 × 1080, Focus starts at (558, 230), width 804. Keep the 90 high search row fixed. Home height is 597, including a 65 high shortcut row. Results can change the body height. On smaller outputs reserve 16 at each edge, move the field up as needed and scroll the body.
- Seven pinned tiles followed by two rows of seven frequent apps, excluding pins. Use 52 icons, 98 × 94 tiles, radius 14 and 108 × 104 center spacing. Center the grid. Reduce columns to fit before shrinking labels. “Všetky aplikácie” opens the scrolling catalog. Keep tile corners and local app rows clear on hover and keyboard selection.
- Open the [favorites menu](docs/decisions/0079-favorite-interactions.md) with a secondary click, Menu or Shift+F10. Show the app name and one action. Drag a grid tile 6 logical pixels to start moving it. A 4 px accent line marks the insertion gap. Use the empty group header for a first favorite. If favorites scroll out of reach, temporarily show their icons over the query row. Escape and outside drops preserve the order.
- Use the [Papirus variant](docs/decisions/0078-application-icons.md) for the surface behind each application icon. Choose Papirus-Dark on dark surfaces and Papirus-Light on light ones. Keep explicit artwork and the letter tile for unresolved icons.
- Window previews use two 368 × 288 cards with a 22 gap and radius 15. Stack when both no longer fit. Fall back to titles for unavailable or private previews. Primary buttons are 48 high with radius 13. Key hints are 30 high with radius 7.
- Elevation starts with flat controls. The panel is opaque with no shadow. Focus has radius 24, a 1 px light rim (#A7DFDB at 25%) and a shadow (0, 12, blur 36, #100B15 at 38%). On the [interactive tiny-skia fallback](docs/decisions/0053-focus-search.md), keep the rim and omit the shadow. Behind Focus use blur 10 and #090F18 at 45%. Readability must survive disabling blur.

## Type and color

Use Adwaita Sans. Sizes below give font size / line height. Use regular 400 and bold 700. Reserve DejaVu Serif for sample document content.

| Role | Size / height | Weight |
| --- | --- | --- |
| Query / query with selection | 26 / 34 or 24 / 32 | Regular |
| Answer | 20 / 28 | Regular |
| Window title / action | 19 / 26 or 18 / 24 | Bold |
| Panel / section / hint | 16 / 22 | Bold for sections, regular for hints |
| App label / key | 15 / 20 | Regular, bold when selected |

Allow two lines for long titles. Ellipsize remaining overflow and expose the full title on focus or hover. Preserve the target and destination in confirmation even if the body needs to scroll.

| Role | sRGB |
| --- | --- |
| Panel and Focus / card | #10232A / #1B333C |
| Selection / key / divider | #25414A / #2B454C / #354950 |
| Text / secondary | #F5FFFF / #B2CCCE |
| Accent / text on accent / error | #75EFD0 / #10232A / #FFABA3 |

Use the fixed accent for reference snapshots and missing palettes. Accept a wallpaper accent only if it preserves 4.5:1 for text including the button label and 3:1 for the outline against both adjacent surfaces. Keep content surfaces opaque.

## Interaction

Use direct manipulation and keyboard shortcuts for routine window management. Keep [AI examples](docs/design/surfaces/README.md) focused on tasks where interpreting information saves effort.

Typing filters locally. Show matching window cards first and a separate launch row per installed app. Label identical titles with distinct numbers. Up and Down change the highlighted result. Enter switches to a window or opens an app. Show Ctrl+N when the app offers a new window. Tab on a window group attaches those handles to the field. Offer the same selection by pointer and let Backspace on an empty instruction remove it. Hide irrelevant shortcuts. Ctrl+Enter explicitly requests AI. Review outbound context before external sharing. Esc cancels pending work and restores the previous task on dismissal.

| State | Visible cue |
| --- | --- |
| Hover | Raised fill #25414A and underline the label |
| Keyboard selection | 2 px accent outline and bold label, independent of hover |
| Pressed | Inset 2 px light edge and fill #2B454C |
| Disabled | Remove activation and show a reason such as “AI je vypnutá” |
| Error | Warning icon, explanation and recovery such as “Okno už nie je otvorené. Vyber iné.” |

Use ease-out for opening (140 ms) and hover (80 ms), ease-in for dismissal (100 ms). Fade only. Update results, focus and press feedback immediately. With reduced motion all durations are 0 ms. Never delay input or confirmation for a transition.

## Screenshots

Follow the [approved capture references](docs/design/screenshots/README.md). Dim only the area outside the selection. Keep the selected pixels sharp and show the output dimensions above the region when space allows. Use the shared panel, selection and accent colors for the floating controls.

## Design checks

[1×](docs/design/checks/focus-1x.png) · [2×](docs/design/checks/focus-2x.png)

The static checks show successive keyboard selections on #FAFAFA and #080B10 with no transition frames. Both long Slovak labels fit two lines at both scales. The outline and weight identify the selection without motion. The opaque interior isolates labels from the backdrop. Relative luminance ratios for the solid colors are:

| Foreground | Focus | Selection | Key |
| --- | ---: | ---: | ---: |
| Text | 15.92 | 10.67 | 10.02 |
| Secondary | 9.59 | 6.42 | 6.03 |
| Accent | 11.59 | 7.76 | 7.29 |
| Error | 8.96 | 6.00 | 5.64 |

Verify keyboard navigation, reduced motion and live palette fallback in the [Iced gallery](README.md#try-the-iced-gallery) from [#15](https://github.com/ziacik/amelie-desktop/issues/15). The [theme](src/theme.rs) checks accent text on each fill above and on cards. Keep implementation screenshots separate from the references.

For the remaining surfaces, check the panel, switcher, settings, notifications and OSD together on bright, dark and busy wallpapers. Identify active windows without compositor borders. Show the snap destination before release. Keep icon weight, spacing and control heights consistent across surfaces.
