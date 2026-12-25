# Remember floating geometry independently of placement

Accepted · 2026-12-24 · [#11](https://github.com/ziacik/amelie-desktop/issues/11) · [Window stack](0014-stacking.md)

The single-output limitation is superseded by [ADR 0020](0020-outputs.md).

## Rationale

Borderless clients need controls that work anywhere inside a window. A snap, a temporary output change or a focus switch should preserve the user's last floating rectangle.

## Consequences

- Store one floating rectangle in logical pixels per mapped window. Derive the maximized or half-output rectangle from the current output. The [preview and placement](../../compositor/src/geometry.rs) use the same size limits and bounds. If the minimum exceeds the available area, keep the top left corner reachable.
- The original Alt modifier for drags is superseded by [ADR 0017](0017-super-drag.md). Moving away from an edge before release cancels the preview. Dropping on an edge preserves the rectangle from before the drag.
- Minimized windows retain their handle and placement. Skip them when drawing, hit testing, cycling and assigning focus. Explicit activation makes the target visible again.
- The [nested backend](0013-nested.md) has one output at a time. Exercise replacement with a smaller Wayland output in the [client test](../../compositor/src/tests.rs). Physical hotplug needs a standalone backend.
