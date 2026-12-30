# Accept translated keywords without a default

Accepted · 2026-12-30 · [#63](https://github.com/ziacik/amelie-desktop/issues/63) · Extends [ADR 0053](0053-focus-search.md) and [ADR 0060](0060-app-launch.md)

## Rationale

The Pamac manager desktop file ships translated keywords without a base `Keywords` key. The entry decoder reports `KeyDoesNotExist`, so the previous iterator discarded the whole application. The localized display name and dotted desktop ID also omit the familiar spelling `pamac-manager`.

## Consequences

- After this specific error, the [catalog](../../src/catalog.rs) supplies an empty keyword fallback in memory only for the main desktop group when translations exist and the default is missing. Require the same decoder to accept the result. Keep the original file and path intact.
- Use this reader for discovery and launch revalidation. Preserve overrides, visibility, `TryExec` and desktop file IDs. Include `StartupWMClass` in local search terms. It never grants permission to run a command or identify the owner of a window.
- Test localized search, hidden entries, a harmless launch through GIO and the [installed Pamac entry](../../README.md#find-pamac-in-focus). System authorization is independent.
