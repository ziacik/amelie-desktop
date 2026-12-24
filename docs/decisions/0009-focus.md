# Use one Focus field with explicit selection

Accepted · 2026-12-24 · [Focus references](../design/context/README.md)

## Rationale

People can recognize a window without knowing its title. Selecting the actual windows removes the need to describe them again. A stable field above the D2 grid keeps local search, commands and questions accessible from Super.

## Consequences

- Keep pinned apps and a compact frequent grid. Show the full catalog on demand. Replace the grid with matches while typing.
- Let users attach and remove specific targets. Keep the selection visible while editing the instruction. Show the effect before confirming a proposed change.
- Search works offline. Invoking a provider requires a deliberate action. A selection identifies targets and confers no permission to read or transmit content.
- Reuse the [action contract](0007-actions.md) and [optional providers](0008-providers.md). Group execution requires explicit handling of stale targets and partial failures. Files and other content remain future experiments.
