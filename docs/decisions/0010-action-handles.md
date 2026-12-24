# Issue separate window and output handles per session

Accepted · 2026-12-24 · [Typed actions](0007-actions.md) · [#6](https://github.com/ziacik/amelie-desktop/issues/6)

## Rationale

Window titles can repeat or change between preview and execution. Native object identifiers may be reused after a window closes or a display disconnects. A pending action must never follow a replacement object.

## Consequences

- Keep the [contract](../../actions/src/lib.rs) in a dependency-free crate. The desktop owner creates one issuer with a fresh session identifier and assigns a new serial on every creation or reconnection.
- Resolve both handles against live objects at execution. Retire mappings on removal. An old handle fails even if the new object looks identical.
- A handle identifies an object. The dispatcher must still authorize the operation and any metadata it returns. Keep native addresses and the mapping table inside the owner.
