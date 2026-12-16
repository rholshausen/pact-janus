---
rust-sdk: minor
---

# pact_verifier's provider API runs on the engine through the `pact_janus_verifier` facade

`pact_janus_verifier` is a crate of the Rust SDK's release whose library is named `pact_verifier` (ADR 0132).
A suite written with pact_verifier moves to it by renaming the dependency:

```toml
pact_verifier = { package = "pact_janus_verifier", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

It has `verify_provider_async` and `verify_provider`, `ProviderInfo`, `PactSource`, `FilterInfo`,
`VerificationOptions`, `PublishOptions`, `ProviderStateExecutor`, `HttpRequestProviderStateExecutor` and
`RequestFilterExecutor`. Each call is one run of the SDK's `Verifier`, which prints the engine's report.
pact_verifier's own tests run on it.

What differs from pact_verifier is in `Documentation/provider-test-migration.md`, "pact_verifier (Rust)".
The main differences:

- A mismatch is the engine's: `pact_verifier::Mismatch`, with a path, a message and an action. A
  `MismatchResult` has no expected and actual interaction.
- A run takes one kind of pact source. Mixing files with a broker or URLs is an `Err`.
- An interaction ID or key used as a filter is an `Err`. So is `run_last_failed_only`.
- A request filter can change the request's method, path, query and headers, but not its body.

`follow_redirects: false` needs an engine released with this one.
