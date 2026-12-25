# Open Focus on a standalone Super tap

Accepted · [#19](https://github.com/ziacik/amelie-desktop/issues/19) · Supersedes the F7 binding in [ADR 0024](0024-smithay-session.md)

## Rationale

The [first experience](../../VISION.md) starts with Super. Waiting until release preserves [window drags](0017-super-drag.md) and leaves F7 available to applications.

## Consequences

- The Smithay desktop forwards both key events. A lone press and matching release of either Super key toggle the same launcher as the panel. See [ADR 0026](0026-toggle-focus.md).
- Another key event, repeat, pointer button, scroll, device removal or seat loss cancels the tap. Synthetic releases during seat loss cannot launch Focus.
- Nested Focus trials retain F7 because the host may reserve Super.
