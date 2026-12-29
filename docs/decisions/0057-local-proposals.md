# Resolve desktop proposals from a private local snapshot

Accepted · 2026-12-29 · [#31](https://github.com/ziacik/amelie-desktop/issues/31) · Replaces the Firefox-only classifier in [ADR 0023](0023-focus-codex.md). Retains its one-time outbound review.

## Rationale

The same short sentence can refer to an application, a particular window or the active window. A model can interpret the sentence without seeing the local catalog or window titles. A later window appearing during a network call must never silently become the selected target.

## Consequences

- The [provider](../../src/provider/intent.rs) accepts a bounded JSON object with an allowlisted action and text selectors. An explicitly requested app launch has one name. A window operation has one selector and only a move accepts a display selector. Shell commands, executable paths, extra arguments, unknown fields and model-supplied handles have no execution path.
- [Focus](../../src/proposal/resolve.rs) keeps a snapshot of the visible choices when starting a request. Resolve app names, XDG categories, window titles, attached scope and the active window locally. Preserve the deterministic fixture independently.
- [Smithay](../../compositor/src/focus/preview.rs) resolves output names and position in layout order. Offer a separate choice for each candidate and show the exact operation, window number and destination before approval. A visible name never authorizes a replacement object.
- Review expires in 60 seconds. Editing or cancellation discards it. A launch checks the exclusive, unlocked layer over the private connection and consumes the approval at the local catalog. Other mutations revalidate the exact action before dismissing the review. Lock closes the channel. No failed mutation is retried.
- The [integration test](../../compositor/src/focus/tests/proposals.rs) uses a private fake CLI, real GTK and terminal clients and a temporary XDG entry. No signed-in account is required.
