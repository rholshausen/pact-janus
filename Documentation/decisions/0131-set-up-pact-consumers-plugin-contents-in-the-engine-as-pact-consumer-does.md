# 0131 — Set up pact_consumer's plugin contents in the engine, as pact_consumer does

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a6c (pact_consumer's plugins)
- **Evidence**: pact-reference at `e441f98c` (pact_consumer 1.4.11): `RequestBuilder::contents`,
  `ResponseBuilder::contents`, `InteractionBuilder::plugin_config`, `MessageInteractionBuilder` and
  `SyncMessageInteractionBuilder`'s `contents_from` and `build`, `PactBuilder::using_plugin` and
  `PluginMockServer`; pact-plugins at `d8d4230`: the CSV, gRPC, protobuf and creditcard Rust consumer
  examples, run on the facade (`sdks/rust/plugin-tests`), and the pacts pact_consumer wrote running them
  (`sdks/rust/plugin-tests/pacts`); `engine/kernel/tests/plugin_recording.rs`;
  [ADR 0116](0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md),
  [ADR 0117](0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md),
  [ADR 0118](0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md),
  [ADR 0129](0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)

## Context

pact_consumer reaches a plugin through pact-plugin-driver, in the test's process. `using_plugin` loads
the plugin. `contents` on an HTTP part, and `contents_from` on a message, ask the plugin that claims the
content type to set the contents up, and a catalogue entry such as `protobuf/transport/grpc` starts the
plugin's own mock. A field can also carry a plugin's rule (`plugin_rule`) and generator
(`Generator::Plugin`).

ADR 0129 kept the plugin driver out of the facade's build, as it kept pact_matching and pact_mock_server
out. The engine already reaches plugins through `janus-plugin-bridge`. The FFI's set-up and pact-jvm's
are both there, picked by `interaction_contents`' `library` (ADR 0118). pact_consumer's set-up is a
third. It takes an HTTP part's contents by part name and types the body with the test's content type,
as neither of the others does. It keys an HTTP part's configuration by the part, as pact-jvm does, but
does not merge the contents together. It keeps an asynchronous message's contents' own configuration,
not the answer's, and drops its metadata rules. And it gives a synchronous message's responses the
request's generators. Each of these reaches the contract, through the configuration a plugin reads
when it verifies, and through the `Content-Type` a mock serves.

A builder in the facade cannot ask a plugin: none is loaded in the test's process. It has to say what
it was given so that the engine can.

## Decision

1. **The facade loads no plugin.** `using_plugin`, on `PactBuilder` and on `PactBuilderAsync`, names the
   plugin in the pact with the version given, or none. Each interaction's calls begin with a
   `using_plugin` call for each plugin the pact names. The session is given `janus-plugin-bridge` from
   `JANUS_PLUGIN_BRIDGE`, as the SDK's verifier is, and loads each plugin when its first call names it.
   With no version, the newest installed is loaded, and the contract records which (ADR 0118
   decision 4). A plugin that cannot be loaded fails when the mock starts or the messages are served,
   not at `using_plugin`.
2. **`interaction_contents` takes `library: pact-rust`**, which sets contents up as pact_consumer does
   (engine-protocol spec §8.2; ported in `engine/kernel/src/legacy/builder/pact_rust.rs`).
   - **An HTTP part** takes the contents that name it, else the contents that name no part. Its
     `Content-Type` is the type the test named, unless the part has one. Its configuration is keyed by
     the part and deep-merged with the other part's.
   - **An asynchronous message** is the first contents, with the body's rules but not the metadata's.
     It records those contents' own configuration.
   - **A synchronous message's** request and responses are the contents that name them, each response
     with the request's generators, and it records the request's configuration.
   - **The pact's configuration** is the part's, with the answer's own. For a synchronous message it is
     the answer's alone.
   - **A type no plugin claims** is set up as each builder's core does. An HTTP part's text, or an
     object's `contents`, is its body. A message's `contents` is its body, written as JSON. A
     synchronous message's `request` and `response` are its parts' bodies.
3. **A builder sets its contents up as no plugin would, and carries what it was given.** `contents`,
   `contents_for_plugin` and a message's `contents_from` with a `pact:content-type` record the type and the
   definition. They carry them to the calls under `pact-janus:contents` in the interaction's plugin
   configuration, which nothing outside the facade reads. When the pact names a plugin, the calls send
   `interaction_contents` after the part's body, and the engine sets the contents up again. Anything
   added after them is sent after them. A synchronous message's responses from that set-up are the
   engine's, and only what was added to them after is sent. `build()` of such a pact has the contents
   no plugin set up, and that key.
4. **A catalogue entry starts the plugin's own mock.** Its last segment names the transport kind. Each
   interaction is added with `create_mock_server_for_transport` and armed, and the transport is started
   after them, as ADR 0117 starts one. `MockServerConfig`'s `transport_config` is passed as the
   transport's `transport-config`, and its address as the host and port. The first verdict reported
   stops the mock, and what it found fails the test as "plugin mock server failed verification".
5. **A field's plugin rule and generator are sent as they are written.** `plugin_rule` and
   `Generator::Plugin` reach the engine through `with_matching_rules` and `with_generators`. The engine
   resolves them to the bridge's `match-field` and `generate-field` (ADR 0113, ADR 0120). `build()` records
   no plugin for them, as pact_consumer's does from the catalogue. A suite names the plugin with
   `using_plugin`, as pact-plugins' example does.
6. **pact-plugins' Rust consumer examples are the evidence.** `sdks/rust/plugin-tests` runs the CSV,
   gRPC, protobuf and creditcard examples at `d8d4230`, changed only where marked. It is a workspace of
   its own, which no release carries, so tonic and prost stay out of the facade's build. Each contract is
   compared with `janus upgrade` of the pact pact_consumer 1.4.11 wrote running the same test. The tests
   skip unless `JANUS_PLUGIN_BRIDGE` and `PACT_PLUGIN_DIR` are set, and `JANUS_PLUGINS_REQUIRED` makes
   that a failure, as CI's `verifier-diff` job sets it.

## Alternatives considered

- **Load the plugin driver in the facade** and set the contents up in the test's process, as
  pact_consumer does. `build()` would carry the plugin's contents. But the driver brings gRPC, protobuf
  and Lua into every suite's build, which ADR 0106 kept out of every Janus binary and ADR 0129 out of the
  facade. The plugin would also run twice, once in the test and once in the bridge that verifies.
- **Send the FFI's set-up** (`library` absent), as pact-js's facade does. Nothing new in the engine. But
  a CSV body would be compared with the last part's configuration, and its `Content-Type` would be the
  plugin's spelling, not the test's. Each would make the contract differ from `janus upgrade` of
  pact_consumer's pact, so a suite that moved would verify differently.
- **Defer every `contents` to the engine** and set nothing up in the builder. The facade would be
  simpler. But a pact that names no plugin would then reach the engine through a call it does not need,
  and the `pact-rust` cases' messages, set up with `contents_from` and no plugin, would be recorded
  through it rather than as S6.1a6b sends them.
- **Carry the contents beside the pact**, in the pact builder, rather than in the interaction's plugin
  configuration. `build()` would be untouched. But an interaction reaches the calls as a `pact_models`
  value through `push_interaction` too, and a side table would have to follow it there.

## Consequences

Easier: a suite that uses pact_consumer's plugins moves by renaming its dependency, and sets
`JANUS_PLUGIN_BRIDGE`. Its contract records what `janus upgrade` of its old pact records, and verifies
through the same bridge. The facade has no plugin dependency.

Harder: the engine has a third library's set-up to keep, ported and pinned by the kernel's tests and the
examples' contracts. A pact built and read back in the test, with `build()`, has the contents no plugin
set up, so a test that asserts on a plugin's body there fails. The migration note marks those rows
`adapted`. pact_consumer's own protobuf test does this, writing the built pact with pact_models and reading
it back, and is left out.
