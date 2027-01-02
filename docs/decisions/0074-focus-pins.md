# Edit a persistent selection of Focus favorites

Interaction superseded by [ADR 0079](0079-favorite-interactions.md) · Persistence retained · [#62](https://github.com/ziacik/amelie-desktop/issues/62) · Extends [ADR 0051](0051-focus-grid.md) and [ADR 0053](0053-focus-search.md)

## Rationale

Focus starts a fresh process for each invocation. Filling every free slot with defaults would restore a favorite immediately after the user removed it. A favorite also needs to survive closing the application's final window.

## Decision

Use the existing [line-oriented pins file](../../src/catalog/home.rs). Only a missing file gets defaults. Treat an existing file as the complete ordered selection, including zero entries. Interpret up to seven distinct visible desktop IDs. Keep pins out of both the frequent rows and the alphabetical rows beneath them. Leave a separate launch row in search even for a pinned application with open windows.

Use the same [local edit](../../src/search.rs) for the tile control, search row and Ctrl+P. A window card is never a pin target. No edit starts an application, records a launch or contacts a provider. Preserve the query and follow the edited application when it is still visible. The preview keeps edits in memory.

The launcher resolves the target against a fresh XDG catalog, compares the visible order with the current file, then writes a temporary file in the same directory and renames it over the old one. Refuse to replace a link or read-only file. Keep the previous selection and show an error on failure.

## Consequences

Short hand-written lists now keep their exact visible length. Absent and hidden IDs do not occupy slots and drop out on the next successful edit. A separate editor can still race the final rename. [Private tests](../../compositor/src/focus/tests/pins.rs) exercise fresh processes against a disposable configuration. [Installed checks](../../README.md#check-focus-favorites) are available for the normal session.
