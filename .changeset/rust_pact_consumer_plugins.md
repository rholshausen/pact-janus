---
rust-sdk: minor
---

# pact_consumer's plugins run on the engine through the `pact_janus_consumer` facade

The facade has pact_consumer's plugin calls: `using_plugin` on `PactBuilder` and `PactBuilderAsync`,
`contents` and `contents_for_plugin` on a request or response, `contents_from` and `contents_for_plugin`
on a message, `PluginInteractionBuilder`, and a catalogue entry such as `protobuf/transport/grpc` given to
`start_mock_server` (ADR 0131). The engine loads each plugin through `janus-plugin-bridge`, which
`JANUS_PLUGIN_BRIDGE` names, and sets the contents up as pact_consumer does. It needs an engine released
with this one.

Three things differ from pact_consumer:

- A plugin that cannot be loaded fails the test when the mock starts or the messages are served, not at
  `using_plugin`.
- `build()` has the contents no plugin set up, so a test that reads a plugin's body back from the built
  pact fails.
- `build()` names no plugin for a `plugin_rule` or a `Generator::Plugin`. Name it with `using_plugin`.

`Documentation/consumer-test-migration.md` gives every spelling's verdict.
