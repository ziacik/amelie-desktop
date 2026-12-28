# Exercise Focus through a private nested session

Accepted · [#13](https://github.com/ziacik/amelie-desktop/issues/13) · Byte protocol superseded by [ADR 0053](0053-focus-search.md).

## Rationale

We need repeatable input while testing selection, cancellation and authorization with live windows. A [recorded request and target](../../fixtures/activate.tsv) supplies the example without credentials. A public socket that accepts confirmations would let other clients act as Focus.

## Consequences

Only the nested trial launches the fixture shell. It hands that child a private socket pair endpoint on standard input. The compositor checks that the child's layer holds exclusive focus. Zero requests a new candidate list. A positive byte selects a one-based row from the latest list, so the trial rejects more than 255 matches. The owner retains the window handles, discards the snapshot on use and checks its 60 second deadline through the [dispatcher](0012-approvals.md). No approval exists before confirmation.

The application ID and title are client claims used only for matching and display. The owner checks the original handle before dismissing the overlay and performing the same activation as manual input. Closing the launcher drops the channel. The fixture protocol is specific to this experiment. A model must never receive this endpoint.
