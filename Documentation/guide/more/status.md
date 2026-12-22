# Project status

Pact Janus is usable today, and is being tried by its first users. It is not yet 1.0.

## What you can rely on

- **Verifying providers.** `janus verify` and the SDKs' verifiers verify v1–v4 pacts as today's verifier
  does, measured against it on every change. This is the most mature part, and the one to start with.
- **Consumer tests** in TypeScript (Vitest, Jest), Java (JUnit 5, Spock), Rust and Ruby (RSpec, Minitest), with
  shapes, variants, HTTP and messages, and the Pact-compatible APIs for existing pact-js, pact-jvm and
  pact_consumer tests. Ruby's covers the `pact` gem 2.x's HTTP and message consumer tests, so far.
- **Provider shapes and `janus check`**, from files.
- **Components**: the built-in ones, declared WASM and subprocess components, and today's Pact plugins
  through the plugin bridge.
- **Every SDK passes the same conformance suite**, against the same engine, so a contract means the same
  thing whichever language wrote it.

## What to expect before 1.0

- **Breaking changes are possible.** Each release's changelog says what changed and whether you need to
  change anything to move to it. Until 1.0, a release that needs you to change something moves the minor
  version (0.8 to 0.9); everything else moves the patch.
- **The native DSL is open for review.** The consumer DSL's spellings and defaults are being put to the
  Pact community before they are frozen; see the
  [native DSL review](https://github.com/rholshausen/pact-janus/blob/main/Documentation/native-dsl-review.md).
- **Packages are on GitHub only.** The SDKs are released from this repository. They are planned to move
  into pact-js, pact-jvm, pact-reference and pact-ruby and to be published to npm, Maven Central, crates.io
  and RubyGems from there.
- **Broker support is partial.** Contracts and verification results work with any Pact Broker today.
  Storing Janus contracts as their own kind, and storing provider shapes, needs changes to the Pact
  Broker that are being proposed now.
- **More languages are planned**, each written from the same specification and held to the same
  conformance suite. Until then, `janus verify` verifies a provider in any language.
- **The name will change.** "Janus" is a codename; the Pact community chooses the final name, and the
  project is built so that a rename is mechanical.

## Versions

| Release | Where to find it |
|---|---|
| Engine and CLI | [releases tagged `v<version>`](https://github.com/rholshausen/pact-janus/releases), [changelog](https://github.com/rholshausen/pact-janus/blob/main/CHANGELOG.md) |
| TypeScript SDK | tagged `typescript-sdk/v<version>`, [changelog](https://github.com/rholshausen/pact-janus/blob/main/sdks/typescript/CHANGELOG.md) |
| JVM SDK | tagged `jvm-sdk/v<version>`, [changelog](https://github.com/rholshausen/pact-janus/blob/main/sdks/jvm/CHANGELOG.md) |
| Rust SDK | tagged `rust-sdk/v<version>`, [changelog](https://github.com/rholshausen/pact-janus/blob/main/sdks/rust/CHANGELOG.md) |
| Ruby SDK | tagged `ruby-sdk/v<version>`, [changelog](https://github.com/rholshausen/pact-janus/blob/main/sdks/ruby/CHANGELOG.md) |

Each SDK release names the engine version it runs. The engine's performance is measured on every merge,
and the trend is charted at [rholshausen.github.io/pact-janus/bench](https://rholshausen.github.io/pact-janus/bench/).

## Feedback

Problems and questions are welcome as [GitHub issues](https://github.com/rholshausen/pact-janus/issues).
The design is discussed on the [Pact MkII RFC](https://github.com/pact-foundation/roadmap/pull/146), and
the plan for the rest of the build is the
[staged implementation plan](https://github.com/rholshausen/pact-janus/blob/main/Documentation/staged-implementation-plan.md).
