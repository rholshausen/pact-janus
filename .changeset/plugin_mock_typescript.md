---
typescript-sdk: minor
---

# pact-js's `startTransport` runs on the facade

In `pact-janus/pact`, `startTransport(transport, address)` after `withPluginContents` runs the test
against the plugin's own mock, such as gRPC (ADR 0117). It used to be refused. The mock serves every
message added since the last `executeTest`, and anything the plugin finds fails the test. A message's
`executeTest` now also clears every other interaction added to the same `Pact`, as pact-js's does. This
needs an engine and a `janus-plugin-bridge` that support it.
