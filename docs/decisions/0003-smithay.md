# Build the compositor with Smithay

Accepted · 2026-12-23 · Target architecture

## Rationale

Amélie needs direct control of stacking, activation and placement. Start nested to exercise these without replacing the login session.

## Consequences

The project owns window policy and hardware integration. Preserve the existing Hyprland session until cutover tests pass.
