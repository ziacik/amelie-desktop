# Build the compositor with Smithay

Accepted · 2026-12-23 · Target architecture

## Rationale

Amélie needs direct control of stacking, activation and placement. Start nested to exercise these without replacing the login session.

## Consequences

The project owns window policy and hardware integration. The temporary requirement to maintain the previous session until hardware parity was superseded by [ADR 0033](0033-login-menu.md).
