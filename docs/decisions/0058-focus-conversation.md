# Keep conversations in the current Focus

Accepted · 2026-12-29 · [#32](https://github.com/ziacik/amelie-desktop/issues/32) · Extends [ADR 0057](0057-local-proposals.md) and the outbound review in [ADR 0023](0023-focus-codex.md).

## Rationale

Follow-up questions need the previous exchange. The user must be able to inspect the exact history before it leaves the machine and end the conversation without affecting local search. An answer must have no authority over the desktop.

## Consequences

- A [structured first response](../../src/provider/intent.rs) may contain an answer. Focus displays it as inert text. [Follow-ups](../../src/provider.rs) bypass the desktop schema and cannot propose actions.
- The [transcript](../../src/conversation.rs) is built by the same function for display and sending. Amélie adds no desktop data, writes no history and uses a fresh ephemeral CLI invocation for each approved request. The provider's own data handling still applies.
- Reject oversized inputs and outputs. A full thread needs a reset before another request. A cancelled request cannot update the new conversation. Esc can stop a pending process but cannot take back text already sent.
- [Offline checks](../../compositor/src/focus/tests/proposals.rs) exercise the real shell with a controlled CLI. A live provider call remains opt-in.
