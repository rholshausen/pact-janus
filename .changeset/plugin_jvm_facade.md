---
jvm-sdk: minor
---

# pact-jvm's plugin DSL runs on the facade

`janus-facade` has the part of pact-jvm's V4 `PactBuilder` that plugin tests use: `usingPlugin`,
`expectsToReceive(description, type)`, `with` and `toPact` (ADR 0118). It used to be refused.
`@MockServerConfig(implementation = Plugin, registryEntry = "protobuf/transport/grpc")` runs a test against
the plugin's own mock, and a test can be given its `V4Interaction.SynchronousMessages` or
`V4Interaction.AsynchronousMessage`. Name the `janus-plugin-bridge` program with `JANUS_PLUGIN_BRIDGE`.
This needs an engine and a bridge that support `library: pact-jvm`.
