# Keep dialogs above their parent windows

Accepted · [#44](https://github.com/ziacik/amelie-desktop/issues/44) · Supersedes the identical stacking and activation order in [ADR 0014](0014-stacking.md) for parented toplevels. Extends [ADR 0020](0020-outputs.md).

## Rationale

An application may keep a toolbox open while the user types in its main window. An open or save dialog can instead require an answer first. Both use `xdg_toplevel.set_parent`. Only an explicit modal hint tells the compositor to block the parent.

## Consequences

- Give each toplevel its own handle. Let the client choose the initial floating dialog size. Center its committed window geometry over the mapped parent and fit it to the same work area. Move descendants with the parent across displays. The user can also move a dialog separately.
- Derive [scene order](../../compositor/src/dialogs.rs) from recent activation. Raise ancestors with the selected window and put children above their ancestors for drawing and hit testing. An exposed non-modal parent can receive keyboard and pointer input.
- For `xdg_dialog_v1.set_modal`, a click on the blocked parent raises the modal dialog and consumes the click. Skip blocked parents in Alt+Tab. Deny a typed activation of a blocked handle to preserve the requested target. Ignore requests to minimize the modal dialog alone. Removing the hint or clearing the parent releases the block.
- Apply parent changes immediately. Ignore an unmapped parent. On unmap, children inherit the departing window's parent. Remapping starts a new lifetime. Closing an active dialog returns focus to its visible parent. Closing a background dialog preserves the current selection.

See the [native tests](../../compositor/src/tests/native/dialogs.rs) and [installed GTK check](../../README.md#test-native-dialogs).
