# Read battery state in the panel

Accepted · [#24](https://github.com/ziacik/amelie-desktop/issues/24)

## Rationale

The panel already wakes every three seconds for the clock and volume. Linux exposes battery status and capacity directly. Reading these files in the panel keeps power updates independent of compositor input and any power service.

## Consequences

[Re-enumerate supplies](../../src/battery.rs) on each refresh, including after resume. Show the first present system battery in name order and skip peripheral batteries. Multiple packs are not aggregated. Keep a single visible warning at or below 15% while discharging. Clear it on recovery. [Check real charger changes](../../README.md#test-battery-status) separately.
