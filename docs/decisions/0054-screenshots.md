# Keep the screenshot selection clear

Accepted · 2026-12-29 · [Visual references](../design/screenshots/README.md) · [#25](https://github.com/ziacik/amelie-desktop/issues/25)

## Rationale

People need to see exactly where a crop cuts through an image or a line of text. Dimming the surrounding desktop preserves context. A thin outline and eight handles make the boundary visible on both light and dark content.

## Consequences

- Keep the selected content at its original brightness. Show the region size in pixels and keep the floating controls clear of the selection where space permits.
- Exclude the dimming, handles, size label and controls from the PNG. Show a thumbnail and dimensions only once the image is available to paste.
- Preserve the direct Print shortcut for all displays and use Shift+Print for region selection. The approved window treatment illustrates a separate target beyond the current acceptance criteria.
