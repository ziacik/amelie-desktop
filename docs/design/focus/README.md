# Focus comparison

[Issue #2](https://github.com/ziacik/amelie-desktop/issues/2) · [Design brief](../../../DESIGN.md)

These are static candidates. Owner selection is pending. Open either image in a row at its original size to compare the same task.

| Direction | Idle panel | Focus after choosing the first match |
| --- | --- | --- |
| A · Lower arc | [![Full-width panel](a-panel.jpg)](a-panel.jpg) | [![Lower list](a-focus.jpg)](a-focus.jpg) |
| B · Side sheet | [![Inset panel](b-panel.jpg)](b-panel.jpg) | [![Left sheet](b-focus.jpg)](b-focus.jpg) |
| C · Window previews | [![Centered panel](c-panel.jpg)](c-panel.jpg) | [![Paired previews](c-focus.jpg)](c-focus.jpg) |

## Same scene

- 1920 × 1080 at 1×. [Montmartre](../../../assets/montmartre.png) fills the screen with a centered crop. Friday 11 September, 18:42, volume 65%.
- Back to front, Firefox with “Vlak do Žiliny”, Firefox with “Výstava plagátov”, then active Poznámky with “Víkend v Žiline”. The darker title bar and panel identify the active window. All content is synthetic.
- The local arc shows Súbory, Terminál, Firefox, Poznámky and Hudba. Firefox is the local app match. Neighbors provide navigation context.
- Adwaita Sans throughout, with DejaVu Serif for document headings and the headings, wordmark and query in B.

## Keyboard walkthrough

1. Press Super from Poznámky and type “Aktivuj Firefox”. Local search stays available. The optional action shows two possible windows. “Len v tomto zariadení” means processing stays on this device.
2. Press ↓ in A or B, or → in C, to select “Výstava plagátov”. This is the pictured state. The outline and check mark identify the proposed target. Typing alone never activates a window.
3. Press the same arrow again to select “Vlak do Žiliny”. Use the opposite arrow to return. Enter activates the selected window and raises it. Esc before confirmation cancels and returns to Poznámky.
4. Alternatively, Tab switches to the app arc. Left and right move between apps. Shift+Tab returns to the proposal.

## Tradeoffs

**A** keeps the familiar arc prominent and puts the query, titles and confirmation on one vertical path. The detached icons and label need a reliable backdrop on bright wallpaper.

**B** places search near the panel launcher and leaves the right side visible. The opaque sheet protects contrast but hides windows on the left. The app arc is far from the query.

**C** helps distinguish similar titles by content. The wider layout leaves less room for long names. Previews would need local compositor support and a title-only fallback for protected or unavailable content. No preview goes to a provider.

Record the owner's choice and requested changes in the [reference index](../README.md) before specifying tokens in [#4](https://github.com/ziacik/amelie-desktop/issues/4).
