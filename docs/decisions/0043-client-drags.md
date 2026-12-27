# Share move and resize between application controls and Super

Accepted · [#42](https://github.com/ziacik/amelie-desktop/issues/42) · Extends [ADR 0015](0015-geometry.md) and [ADR 0017](0017-super-drag.md).

## Rationale

Firefox and GTK draw their own title bars and resize handles. The application knows which press should start a drag. The compositor owns the pointer, work area, output transitions and snap preview. A client can wait for motion before requesting a move and can round a resize to its own size increments.

## Consequences

- Accept an xdg move or resize only for a live implicit pointer press on the requesting toplevel or its subsurface. Check the seat, serial, focus and grab type. Keep popup, lock and fullscreen input separate.
- Transfer the press to the [existing drag path](../../compositor/src/input.rs). Use the original pointer location and the client's committed rectangle. Super keeps the saved desktop rectangle unless a larger committed size shifts the visible origin. Fit the restored window to the work area using its committed size before starting the next drag. Both paths use the same [geometry](../../compositor/src/geometry.rs), snap preview and output moves. Applications retain ownership of their decorations.
- Send the resizing state during the drag. Anchor the opposite side using the size the client actually commits, including after release until it commits the final configure. Drawing and pointer targeting use the same origin. Consume the matching button release even if the window disappears first.

See the [native client tests](../../compositor/src/tests/native/drag.rs) and [installed session checks](../../README.md#test-native-move-and-resize).
