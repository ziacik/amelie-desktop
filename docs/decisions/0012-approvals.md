# Keep one pending approval per agent session

Accepted · 2026-12-24 · [#7](https://github.com/ziacik/amelie-desktop/issues/7) · [Typed actions](0007-actions.md)

## Rationale

An agent can repeat a proposal or change its target between preview and execution. Identical actions may also be proposed by different agents. The shell needs to distinguish each confirmation without trusting caller details in model output.

## Consequences

- Keep one [dispatcher](../../actions/src/dispatcher.rs) per trusted agent session. The shell selects the entry point, owns the grants and retains an opaque in-process approval. Providers receive no capability or direct access to the dispatcher.
- A new approval replaces the previous one. Match allocation identity, operation and all handles. Check the monotonic deadline at execution and consume the approval before attempting the operation, including when a target has disappeared.
- Cancel on dismissal, grant changes or lock. Propagate session events to every dispatcher. Serialize these events with execution on the desktop owner. Queue requests before checking them and resolve handles in the same synchronous call.
- Discovery and title access are separate. Neither authorizes external sharing. Keep titles out of debug output. A future IPC boundary will need a trusted mapping to these local approvals.
