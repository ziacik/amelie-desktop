# Route Smithay audio keys through WirePlumber

Accepted · [#38](https://github.com/ziacik/amelie-desktop/issues/38) · Extends [ADR 0029](0029-brightness.md)

[ADR 0067](0067-sound-settings.md) supersedes the location of audio feedback in the installed session.

## Rationale

The panel already uses WirePlumber. The [controls worker](../../compositor/src/standalone/controls.rs) can reuse its queue, seat cancellation and repeat timing for audio. Resolving a default separately for each command could change one device and report the level of another.

## Consequences

- The [audio handler](../../compositor/src/standalone/controls/audio.rs) resolves the default node ID on each press or repeat. Read, write and verification use that ID. A change of default applies on the next step. A step in progress can finish after seat loss.
- Use the C locale and the whole percentages reported by `wpctl get-volume`. Volume steps preserve mute. Only volume up and down repeat. Each mute key affects one device once per press.
- The worker uses `/usr/bin/timeout` to limit each `wpctl` call to two seconds with one second to exit. Slow calls can delay brightness on the same worker. Missing devices, failed commands and unexpected readback suppress feedback and stop the repeat.
- Keep the existing [panel indicator](../../src/feedback.rs) until [#17](https://github.com/ziacik/amelie-desktop/issues/17). Check the [installed session](../../README.md#test-audio-keys) separately.
