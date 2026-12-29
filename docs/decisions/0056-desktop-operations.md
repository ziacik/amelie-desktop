# Resolve each desktop action at its owner

Accepted · 2026-12-29 · [#30](https://github.com/ziacik/amelie-desktop/issues/30) · Extends [typed operations](0007-actions.md), [handles](0010-action-handles.md) and [approvals](0012-approvals.md).

## Rationale

An installed app can have several windows, or none. Names collide and a reconnected display can have the same connector name. The owner of each resource must check what still exists when an action runs. GIO can reuse an existing process and Wayland clients acknowledge configuration asynchronously.

## Consequences

- The [shell](../../src/catalog/actions.rs) resolves a desktop file ID including its suffix against the visible XDG catalog again at launch. GIO receives just that local file path. A successful exit confirms acceptance of the launch request. The manual Ctrl+N command remains limited to an advertised desktop action.
- The [compositor](../../compositor/src/actions.rs) owns window and output discovery and mutations. Output order follows the desktop layout. Names only narrow the choices. Review retains an exact session handle for each live target. The recorded example selects its own aliases in Focus and sends an explicit set of candidates. An empty set matches nothing.
- Activation confirms keyboard focus and stacking. Movement confirms the destination. Placement results describe compositor state after layout. The [native tests](../../compositor/src/tests/native/actions.rs) also check the client configuration and committed bounds. Restoring a minimized window preserves its placement. Restoring a visible tiled or maximized window returns to its saved floating rectangle.
- Both entry points use the same operations. Discovery, titles and mutation have distinct grants. One confirmation covers one operation and all of its arguments, including the side of a snap. Failed and expired attempts consume the matching approval.
