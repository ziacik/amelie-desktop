# Derive keyboard focus from the window stack

Accepted · 2026-12-24 · [#10](https://github.com/ziacik/amelie-desktop/issues/10) · [Floating windows](0004-windows.md)

[ADR 0018](0018-layers.md) supersedes the keyboard rule while an exclusive layer is mapped.
[ADR 0035](0035-show-desktop.md) suspends application focus while Show Desktop is active.

[ADR 0042](0042-popups.md) gives the top grabbing popup keyboard focus while its parent window stays active.

[ADR 0048](0048-dialogs.md) supersedes the shared order for dialogs. A non-modal child remains visible above its focused parent.

[ADR 0052](0052-switcher.md) supersedes immediate activation during Alt+Tab. Only releasing Alt commits the selection.

## Rationale

An independent active window can receive typing while hidden behind another window. Raising a window must preserve its position and keep it reachable on the next switch.

## Consequences

- The [compositor](../../compositor/src/shell.rs) keeps mapped windows in stacking order. Drawing and pointer hit testing walk from front to back. While the host has focus, the front window receives keyboard input. Removing it exposes the next recipient.
- Manual activation resolves a [live handle](0010-action-handles.md), raises the target and checks seat focus before returning success. Losing host focus clears keyboard focus and preserves the stack.
- [Alt+Tab](../../compositor/src/input.rs) keeps the starting order for the duration of the chord. Shift reverses direction. Mapping, removing or clicking a window resets the cycle.
