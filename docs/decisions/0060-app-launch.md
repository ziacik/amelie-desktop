# Keep app sandboxing optional at launch

Accepted · 2026-12-29 · Extends [ADR 0056](0056-desktop-operations.md).

## Rationale

People may want to isolate an archive extractor while keeping their development tools unrestricted. A shared launch path lets us add that choice later without rewriting each desktop control.

## Consequences

- Route Amélie app launches, including advertised desktop actions, through the same shell entry point. Resolve the desktop file ID against the current XDG catalog before handing off to GIO or another backend. Keep a single place there for a future policy check. Preserve existing agent approvals in every mode.
- Keep ordinary launches working without a sandbox backend. Future policy can apply to selected apps or to all managed launches with explicit exceptions. If isolation is required and unavailable, report the failure instead of silently launching unrestricted.
- A desktop file ID selects a policy. It cannot prove the identity or confinement of a running process. Account for D-Bus activation and reuse of existing instances before claiming isolation. Direct launches outside Amélie are outside this policy.
- When changing launch paths, test that manual and approved agent requests reach the same check and that advertised actions cannot bypass it. Sandbox implementation is separate future work.
