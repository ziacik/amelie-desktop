# Let the application decide whether to close

Accepted · [#43](https://github.com/ziacik/amelie-desktop/issues/43) · Extends [ADR 0014](0014-stacking.md).

## Rationale

A window can contain unsaved work and a process can own several windows. Only the application can decide whether to save, ask for confirmation or keep the window open.

## Consequences

The [keyboard shortcut](../../compositor/src/input.rs) sends one `xdg_toplevel.close` when the frontmost eligible window owns keyboard focus and no keyboard grab is active. Consume repeats and the matching F4 release even if the application has already closed. Leave the stack unchanged until normal unmap or disconnect handling restores focus. This shortcut grants no new agent capability.

See the [native client tests](../../compositor/src/tests/native.rs) and [installed session check](../../README.md#test-altf4).
