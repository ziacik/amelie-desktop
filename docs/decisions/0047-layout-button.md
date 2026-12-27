# Switch layouts from the panel

Accepted · [#47](https://github.com/ziacik/amelie-desktop/issues/47) · Extends [ADR 0046](0046-layouts.md).

## Rationale

A fixed target beside the clock stays in place when battery and audio labels change. A hint inside the panel makes the shortcut discoverable without taking keyboard focus.

## Consequences

The [panel button](../../src/ui.rs) sends a switch request over the existing private socket. Smithay runs the [same operation](../../compositor/src/input.rs) as Super+Space and reports the resulting group. The button keeps its previous label until that update arrives. [Check both input paths](../../README.md#test-slovak-input) with the terminal focused.
