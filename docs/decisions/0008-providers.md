# Keep providers optional and replaceable

Accepted · 2026-12-23 · Target architecture

## Rationale

Local desktop use must survive network loss and provider failures. Users choose what context to share.

## Consequences

Start with an offline fixture. Allow local and hosted adapters including OpenAI later. Keep MCP behind the same permission checks. No provider is required at login.
