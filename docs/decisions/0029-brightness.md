# Handle brightness keys in the installed Smithay session

Accepted · [#37](https://github.com/ziacik/amelie-desktop/issues/37) · Extends [ADR 0024](0024-smithay-session.md)

## Rationale

The compositor receives the physical keys even when Focus owns the keyboard. Running a device helper on that thread could stall input and drawing. The panel already accepts transient feedback on a per-display socket.

## Consequences

- Only the installed Smithay desktop consumes the five brightness keys. They cancel a pending Super tap. A bounded queue sends presses to [one worker](../../compositor/src/standalone/controls.rs). Release cancels repeats, while seat loss or device removal also invalidates queued presses. A write already in progress may finish. If the queue fills, new presses are dropped without blocking input.
- Adjustments repeat after 400 ms and then 80 ms after each completed change. The keyboard light toggle fires once per press. The display minimum is one hardware unit, matching the existing session. The keyboard light can reach zero.
- [Device selection](../../compositor/src/standalone/controls/brightness.rs) uses the first backlight by name and the first LED containing `kbd_backlight` by name. This assumes one internal backlight and one keyboard light. No privileged helper is installed. The session needs `brightnessctl` and permission to change the selected device.
- Send only confirmed levels to the [panel](../../src/feedback.rs). A missing or restarting panel does not stop adjustments. Keep the existing indicator until [#17](https://github.com/ziacik/amelie-desktop/issues/17). Verify physical effects with the [hardware procedure](../../README.md#test-brightness-keys).
