## 0.1.6 (2026-12-23)

The SDK runs janus-engine 0.9.3, where it ran 0.9.2: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.3) says what changed.

### Fixes

#### The bindings know the `description-made` finding

The generated vocabularies have `description-made`, the finding an upgrade reports for an interaction whose pact gave no
description.

#### A body too deep for the engine fails the test

A body nested deeper than the engine reads, about 60 objects, fails its test with the engine's `malformed-frame` error.
With the TypeScript and Rust SDKs the test waited for ever, and with the JVM SDK it failed with a `JanusEmbeddingException`,
where it is now the `JanusEngineException` any other engine error is.

#### A failed verification says why

The failure `verify` ends with gives the reason a run ended early: the engine's error, as when a broker has no pacts for
the provider, or the hook that aborted the run and what it said. It also gives a failed result's own error, a state
handler's say, and names the hook.

## 0.1.5 (2026-12-22)

The SDK runs janus-engine 0.9.2, where it ran 0.9.1: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.2) says what changed.

### Fixes

#### The SDK runs janus-engine 0.9.1

The SDK runs janus-engine 0.9.1, where it ran 0.9.0: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.1) says what changed.

#### A `produce-message` hook is told what type of message is expected

A hook's context has `interaction.pact-message.content-type`: the type a pact's message says its contents are, or a
contract's says its message is. A hook that has a message's octets and no type for them can label them with it.
Nothing changes for a hook that does not read it, and a message produced with no type is held to the same checks as
before. The SDKs' generated types for a hook's context name it.

## 0.1.4 (2026-12-21)

The SDK runs janus-engine 0.9.0, where it ran 0.8.6: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.0) says what changed.

### Fixes

#### The bindings name the `empty-body-admitted` upgrade finding

`janus upgrade` reports it for a pattern on a whole text or binary body that admits an empty one, which a pact's
own verification fails.

## 0.1.3 (2026-12-21)

### Fixes

#### The SDK runs janus-engine 0.8.6

The SDK runs janus-engine 0.8.6, where it ran 0.8.5: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.8.6) says what changed.

## 0.1.2 (2026-12-18)

The SDK runs janus-engine 0.8.5, where it ran 0.8.4: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.8.5) says what changed.

### Fixes

#### The protocol bindings carry a mismatch's `folded` count

The generated `Mismatch` type has `folded`, the number of checks under its path that found the same
value absent, which an engine with ADR 0134 reports. Nothing the SDK does changes.

#### pact_janus_verifier's documentation points to the SDK's in-process message producer

The facade, like pact_verifier, asks for a message over HTTP. Its crate documentation now shows the
Rust SDK's own `pact_janus::Verifier::message` and `ProducedMessage`, which produce a message in the
test with no HTTP endpoint. Nothing else changed.

#### The SDK has a README

The package now carries a README: how to install it from its GitHub release, how it finds its engine
(`JANUS_ENGINE`, `JANUS_ENGINE_CACHE`, `JANUS_ENGINE_MIRROR`), a consumer and a provider test, how a
pact-js or pact_consumer/pact_verifier suite moves to it, and logging. Nothing the SDK does changed.

## 0.1.1 (2026-12-16)

The SDK runs janus-engine 0.8.4, where it ran 0.8.3: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.8.4) says what changed.

### Features

#### pact_consumer's HTTP builders run on the engine, through the `pact_janus_consumer` facade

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

The mock server's `status()` and `metrics()` are not provided.
`Documentation/consumer-test-migration.md` gives every spelling's verdict.

#### pact_consumer's messages run on the engine through the `pact_janus_consumer` facade

The facade has pact_consumer's message builders: `PactBuilder::new_v3_message`, `message_interaction`,
`synchronous_message_interaction` (on `PactBuilderAsync` too), and the iterators `messages()`,
`v3_messages()` and `synchronous_messages()` (ADR 0130). Each iterator hands the test every message of
its kind as the engine serves it, with each generator's value filled. Dropping it reports each message's
verdict and writes the contract.

Two things differ from pact_consumer:

- A message the test never took from the iterator fails the test, and no contract is written.
- An asynchronous and a synchronous message between one consumer and provider must not share both a
  description and provider states: the second test to write the contract fails with `contract-conflict`.

A synchronous message's metadata, and its responses after the first, are not recorded.
`Documentation/consumer-test-migration.md` gives every spelling's verdict.

#### pact_consumer's plugins run on the engine through the `pact_janus_consumer` facade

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

#### pact_verifier's provider API runs on the engine through the `pact_janus_verifier` facade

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

## 0.1.0 (2026-12-16)

The SDK runs janus-engine 0.8.3, where it ran 0.8.2: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.8.3) says what changed.

### Features

#### The Rust SDK is released, and fetches the engine it was released with

The Rust SDK, `pact_janus`, is released as a GitHub release of its own, tagged `rust-sdk/v<version>`
(ADR 0128). A test crate depends on it through that tag:

```bash
cargo add --dev pact_janus --git https://github.com/rholshausen/pact-janus --tag rust-sdk/v<version>
```

It is not published to crates.io. The release also carries `pact_janus-<version>.crate`, the sources
`cargo package` wrote, for a build that vendors its dependencies. Every file is in `SHA256SUMS` and has a
build provenance attestation.

It covers consumer tests (`Janus`, `execute` and `execute_async`), provider verification (`Verifier`),
recording a provider's shape (`ShapeRecorder`), and a test file's tests sharing one `Janus`, finalised
after the last of them (`finalise_at_exit`). It runs the `janus-engine` its pin names, which it fetches
on first use and checks against the pinned digest. `JANUS_ENGINE` names another engine, and
`JANUS_ENGINE_MIRROR` names a server to fetch it from.
