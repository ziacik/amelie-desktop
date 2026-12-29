# Screenshot selection and confirmation

Approved visual direction · 2026-12-29 · [ADR 0054](../../decisions/0054-screenshots.md) · [#25](https://github.com/ziacik/amelie-desktop/issues/25)

| Oblasť | Okno |
| --- | --- |
| [![Region with eight handles](region.png)](region.png) | [![Selected window](window.png)](window.png) |
| **Obrazovka** | **Confirmation** |
| [![Full display](screen.png)](screen.png) | [![Clipboard preview](confirmation.png)](confirmation.png) |

These are static frames from the interactive prototype at 1920 × 1080 and 1× scale. The scene uses the [Montmartre wallpaper](../../../assets/montmartre.png), Adwaita Sans and a synthetic Firefox window with a DejaVu Serif heading. The prototype simulates clipboard success.

In the prototype, 1, 2 and 3 select the region, window and screen respectively. Drag the region or move it with the arrow keys. Hold Shift with an arrow to move ten pixels. Enter confirms and Esc cancels. The numeric shortcuts and the “Nová snímka” replay button belong to the demo.

For native verification, press Shift+Print, select a region across two displays and confirm. Paste into a Wayland application and compare the dimensions and content with the selection. Repeat with Esc and verify the previous clipboard contents survive. Print alone should copy all displays immediately. Verify that capture is blocked while locked.
