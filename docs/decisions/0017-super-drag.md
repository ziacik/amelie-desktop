# Use Super for window drags

Accepted · 2026-12-25 · [#11](https://github.com/ziacik/amelie-desktop/issues/11) · Supersedes the drag modifier in [ADR 0015](0015-geometry.md)

## Rationale

Use the same modifier for direct window manipulation as the installed session. Leave Alt drags available to applications.

## Consequences

- Hold Super and drag with the left button to move or snap, or with the right button to resize. Keyboard shortcuts are unchanged.
- The host can intercept Super before the [nested compositor](../../compositor/src/input.rs) receives it. The [client test](../../compositor/src/tests.rs) injects input directly into the nested seat without changing host settings.
