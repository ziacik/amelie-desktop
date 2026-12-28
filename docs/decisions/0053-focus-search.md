# Search apps and windows in one local field

Accepted · [#29](https://github.com/ziacik/amelie-desktop/issues/29) · Implements [ADR 0009](0009-focus.md). Supersedes the byte protocol in [ADR 0021](0021-focus-fixture.md) and extends [ADR 0051](0051-focus-grid.md) and [ADR 0052](0052-switcher.md).

## Rationale

An application can own several windows with identical titles. Opening its desktop entry can create another window or reuse an existing one. The user needs a direct way to switch to a particular window and a visible way to keep the current matches while typing an instruction. Both operations must work offline.

## Consequences

- The compositor sends bounded titles, app IDs, preview availability and short-lived references over the [private launcher connection](../../src/focus.rs). It checks the owning process, exclusive layer, keyboard focus and lock state. Workers frame messages off the compositor thread. Each reference maps to one [session handle](0010-action-handles.md) for the life of one launcher. A closed slot stays retired.
- [Focus](../../src/search.rs) groups matching windows by app ID in activation order. Up and Down visit each card before the app rows. Enter or a click activates a window through the manual dispatcher. The app row uses GIO. Ctrl+N requires an unambiguous desktop entry with an explicit non-terminal `new-window` or `new-empty-window` action. Successful app launches count toward home ranking. Switching windows leaves it unchanged.
- The compositor draws visible previews into the [card bounds](../../src/grid.rs) and rechecks the Alt+Tab privacy preference on each draw. Missing IDs and private apps get title-only cards. Window titles and app IDs are client claims. Only the local catalog supplies executable paths and arguments.
- Apply the [gallery shadow rule](0049-gallery.md) to [interactive Focus](../../src/ui/focus.rs). During partial redraws tiny-skia 0.14 repeatedly paints the shadow over unchanged text and outlines. Check the active renderer at draw time so a fallback from wgpu retains a legible rim. Keep the shadow on wgpu and in full-scene exports.
- Tab or the group button freezes the matching references in the field. A missing member blocks the selection until the user removes it. A new matching window never joins automatically. Editing and keyboard actions travel through the same Iced control to preserve their order within one input batch.
- Attaching a group grants no content access. The [sharing review](0023-focus-codex.md) still covers only the typed line and the fixed classifier instruction. A proposed Firefox activation is restricted locally to the attached windows, if any. The user chooses and confirms one live target under the existing 60-second deadline. Group execution remains open.
- Check [installed behavior](../../README.md#test-local-window-search) separately from the [composed test frames](../../compositor/src/focus/tests.rs).
