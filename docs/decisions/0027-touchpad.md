# Configure standalone touchpads through libinput

Accepted · [#20](https://github.com/ziacik/amelie-desktop/issues/20) · [#34](https://github.com/ziacik/amelie-desktop/issues/34)

## Rationale

Libinput can distinguish taps from physical clicks and apply natural scrolling per device. Reversing scroll deltas at the seat would also affect mouse wheels. A missing finger axis and a zero delta on a present axis have different meanings.

## Consequences

- On discovery, reconnect and session resume, configure only devices tagged as touchpads by udev. Enable supported taps, tap dragging without drag lock and natural scrolling independently. Unsupported settings never prevent login. The nested host retains its own configuration.
- Forward the scroll direction metadata. Send an explicit Wayland stop for each ending finger axis because Smithay suppresses zero values. Verify Firefox separately on hardware.
