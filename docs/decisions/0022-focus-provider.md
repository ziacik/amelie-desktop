# Classify explicit Focus requests on loopback

Superseded by [ADR 0023](0023-focus-codex.md) · [#14](https://github.com/ziacik/amelie-desktop/issues/14)

## Rationale

The [nested preview](0021-focus-fixture.md) already resolves Firefox windows locally and requires confirmation. A single intent lets us try different Slovak phrasings without disclosing window metadata or letting a model choose a handle.

## Consequences

The [provider](../../src/provider.rs) runs in Focus. The fixture stays offline. The original llama-server trial trusts the process listening on loopback to keep the shared text local. No proxy, redirects, credentials or automatic model downloads are needed.

Only a complete single answer containing the activation token can start discovery. The shell drops the request on cancellation or editing and ignores late replies by generation. Cancellation cannot recall data already sent. The compositor retains the private channel, target lifetime checks and one-use approval from ADR 0021. Provider failure leaves manual controls available.
