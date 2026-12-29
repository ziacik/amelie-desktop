# Follow keyboard focus for Wayland clipboard offers

Accepted · [#36](https://github.com/ziacik/amelie-desktop/issues/36) · Extends [ADR 0014](0014-stacking.md) and [ADR 0018](0018-layers.md)

[ADR 0055](0055-capture.md) supersedes the no-content rule for the current screenshot. Client-owned clipboard transfers remain unchanged.

## Rationale

Registering the data device manager lets clients publish a selection. Smithay also needs the receiving client when keyboard focus changes. The same seat callback covers clicks, Alt+Tab, exclusive layers and loss of host focus.

## Consequences

- [Input handling](../../compositor/src/input.rs) gives Smithay the focused surface's client or no client. Smithay handles selection replacement and clearing. The source sends data directly to the receiver.
- A background owner can disconnect while the recipient keeps focus. Remember the client ID accepted for the current selection and clear the offer after [dispatch](../../compositor/src/main.rs) if that client is gone.
- Amélie keeps no clipboard contents or history. Nested clients share their own selection without importing the host clipboard. Primary selection and drag and drop remain separate work.
- Exercise two native clients in the [integration tests](../../compositor/src/tests.rs) and verify [GNOME Terminal in the installed session](../../README.md#test-clipboard-text).
