## 0.1.2 (2026-12-23)

The SDK runs janus-engine 0.9.3, where it ran 0.9.2: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.3) says what changed.

### Fixes

#### The bindings know the `description-made` finding

The generated vocabularies have `description-made`, the finding an upgrade reports for an interaction whose pact gave no
description.

#### A failed verification says why

The failure `verify` ends with gives the reason a run ended early: the engine's error, as when a broker has no pacts for
the provider, or the hook that aborted the run and what it said. It also gives a failed result's own error, a state
handler's say, and names the hook.

## 0.1.1 (2026-12-22)

The SDK runs janus-engine 0.9.2, where it ran 0.9.1: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.2) says what changed.

### Features

#### A suite written with the pact gem runs on the engine

`pact_janus_facade`, a second gem of this release, has the pact gem 2.x's API. For consumer tests it has
`has_http_pact_between`, `has_message_pact_between`, `has_grpc_pact_between` and the plugin ones,
`new_interaction`, the builders' calls, and every matcher and generator. It answers to `require "pact/rspec"`, so a suite moves by its `Gemfile` alone:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

A test records what `janus upgrade` would write from the pact the gem writes. What each call does, and the few
that differ, is in the
[consumer test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby).
A test that uses a pact plugin, gRPC's included, runs through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE`
names.

For provider tests it has `http_pact_provider`, `message_pact_provider`, `grpc_pact_provider` and
`mixed_pact_provider`, `provider_state`, `handle_message`, `Pact.configure`, the pact gem's environment variables and
`rake pact:verify`. A test is one run of the SDK's `Verifier`, with the Rack application or the Gruf services served
while it lasts. The
[provider test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/provider-test-migration.md#pact-ruby)
say what each does. A test whose filter admits no interaction, or that handles no message of the pact's description, fails
here, where the pact gem passed it.

The pact gem's 1.x API is not in it.

### Fixes

#### A `produce-message` hook is told what type of message is expected

A hook's context has `interaction.pact-message.content-type`: the type a pact's message says its contents are, or a
contract's says its message is. A hook that has a message's octets and no type for them can label them with it.
Nothing changes for a hook that does not read it, and a message produced with no type is held to the same checks as
before. The SDKs' generated types for a hook's context name it.

#### A verification that ended before it verified anything says why

`VerificationFailedError`'s message has the engine's reason when a run ends early, as when a broker has no pacts for the
provider, or refuses its credentials. It said only that the verification had failed.

## 0.1.0 (2026-12-22)

The SDK runs janus-engine 0.9.1, where it ran 0.9.0: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.1) says what changed.

### Features

#### The Ruby SDK is released, and fetches the engine it was released with

The Ruby SDK, the gem `pact_janus`, is released as a GitHub release of its own, tagged `ruby-sdk/v<version>`
(ADR 0141). A bundle depends on it through that tag:

```ruby
gem "pact_janus", git: "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"
```

It is not published to RubyGems. The release also carries `pact_janus-<version>.gem`, for a bundle that keeps
its gems in `vendor/cache`. Every file is in `SHA256SUMS` and has a build provenance attestation.

It needs Ruby 3.2 or later, and depends on no other gem. It covers consumer tests (`PactJanus::Janus`),
provider verification (`PactJanus::Verifier`) and recording a provider's shape (`PactJanus::ShapeRecorder`).
`pact_janus/rspec` and `pact_janus/minitest` finalise a suite's contract after its last test, and make each
variant a test of its own. It runs the `janus-engine` its pin names, which it fetches on first use and checks
against the pinned digest. `JANUS_ENGINE` names another engine, and `JANUS_ENGINE_MIRROR` a server to fetch it
from.
