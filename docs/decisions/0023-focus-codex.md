# Use Codex with ChatGPT sign-in for optional Focus proposals

Accepted · [#14](https://github.com/ziacik/amelie-desktop/issues/14) · Supersedes [ADR 0022](0022-focus-provider.md)

The Firefox-only classifier is superseded by [ADR 0057](0057-local-proposals.md).

## Rationale

Running a local model requires more hardware than the target desktop can spare. The owner prefers existing ChatGPT access. The [Codex CLI](https://developers.openai.com/codex/auth/) handles authentication and cloud inference. Amélie needs no API key or model files.

## Consequences

The [nested trial](../../README.md#try-codex-with-chatgpt) adds a separate one-time sharing review before contacting Codex. Editing or cancelling invalidates the review. The shell checks ChatGPT login, runs an ephemeral classifier in an empty directory with shell tools disabled and accepts only the Firefox activation token. Window discovery and approval stay in the [private preview](0021-focus-fixture.md).

This relies on a trusted CLI, its login status format and feature flags. Unsupported versions, network outages or account limits can prevent proposals. The offline fixture and manual actions remain independent. Cancellation stops waiting and drops the child process. It cannot retract text already shared.
