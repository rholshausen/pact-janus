---
rust-sdk: minor
---

# pact_consumer's HTTP builders run on the engine, through the `pact_janus_consumer` facade

A test suite written with pact-reference's `pact_consumer` moves to Janus by renaming its dependency,
with no change to its source (ADR 0129):

```toml
[dev-dependencies]
pact_consumer = { package = "pact_janus_consumer", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

The facade is pact_consumer's `PactBuilder`, `PactBuilderAsync`, interaction, request and response
builders, and patterns (`like!`, `each_like!`, `term!`, `json_pattern!`, `object_matching!`,
`datetime!`), ported with their names. They build the `pact_models` pact pact_consumer builds, and the
facade depends on `pact_models` but on neither `pact_matching` nor `pact_mock_server`. A mock server is
an engine session. Dropping it reports the test's verdict, and panics as pact_consumer's does when a
request did not match or an interaction was never called. Otherwise it writes a Janus contract,
`<consumer>-<provider>.janus.json`, where pact_consumer wrote its pact.

Messages, plugins and the mock server's `status()` and `metrics()` are not provided yet.
`Documentation/consumer-test-migration.md` gives every spelling's verdict.
