# Moving from Pact

Pact Janus is built so that a team using Pact today can move one step at a time, without coordinating
every consumer and provider at once. The order that works is: **providers first, then consumers' existing
tests, then new tests in the Janus DSL.**

## 1. Providers: switch the verifier

A provider can verify the pacts its consumers already publish, unchanged, with `janus verify` or an SDK's
`Verifier`. v1 to v4 pact files, HTTP and message interactions, provider states, generators, plugins, the
Pact Broker with pending and WIP pacts: all are read and verified as today's verifier does.

That claim is measured, not asserted: the project's CI runs today's `pact_verifier_cli` and `janus verify`
over a corpus of real pacts and fails on any verdict they disagree on that is not listed and explained.
The handful of deliberate differences are in the
[verifier migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/verifier-migration.md),
which also map every `pact_verifier_cli` option.

| You use today | Use |
|---|---|
| `pact_verifier_cli` | `janus verify`, with the same options and environment variables |
| pact-js's `Verifier`, `MessageProviderPact` | `pact-janus/verifier` (same API), or `Verifier` from `pact-janus` |
| pact-jvm's JUnit 5 provider tests | `JanusProviderExtension`, with `@State` and `@ProvidesMessage` |
| pact_verifier (Rust) | `pact_janus_verifier`, as the library `pact_verifier` (same API) |

The per-option and per-method details are in the
[provider test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/provider-test-migration.md).

Once a provider verifies with Pact Janus, its consumers can publish Janus contracts as well as pacts.

## 2. Consumers: run your existing tests on the engine

Every SDK has a compatibility layer with the API you use today. Your tests change their imports, or their
dependency's name, and run as they did:

| Today | Change to |
|---|---|
| pact-js: `@pact-foundation/pact` (`PactV3`, `PactV4`, `MatchersV3`, `MessageConsumerPact`, …) | `pact-janus/pact` |
| pact-jvm JUnit 5: imports from `au.com.dius.pact.` | imports from `io.pact.janus.facade.`, depending on `io.pact.janus:janus-facade` |
| pact_consumer (Rust) | `pact_consumer = { package = "pact_janus_consumer", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }` |
| the `pact` gem 2.x (Ruby), consumer tests | the gem `pact_janus_facade`, in that gem's place ([below](#the-pact-gem)) |

These tests write a Janus contract (`<consumer>-<provider>.janus.json`), converted from the interaction
your test built exactly as `janus upgrade` converts a pact. Each test still runs once, against its
example. Two things differ from a pact file:

- **Credentials are redacted.** `Authorization`, `Cookie` and similar headers are recorded as
  `"[redacted]"`; the provider supplies its own (a request filter, or `-H`).
- **The provider must verify with Pact Janus**, because the file is a Janus contract. That is why providers
  move first.

> **Do not publish a Janus contract to a provider that still uses today's verifier.** The Rust and JVM
> verifiers do not refuse it: they read it as an empty pact, send `GET /`, and pass if the answer is a 200.
> If they publish that result, `can-i-deploy` says yes to a provider that was never checked. Move every
> provider the consumer has a contract with, on every branch that verifies, before the consumer publishes.

What each option, matcher and builder does on the engine (kept, adapted, or dropped with what to do
instead) is in the
[consumer test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md).
JUnit 4 is not supported.

### The pact gem

`pact_janus_facade` takes the place of `pact` in the `Gemfile`, and answers to the same `require "pact/rspec"`:

```ruby
group :test do
  git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
    gem "pact_janus"
    gem "pact_janus_facade"
  end
end
```

It has the 2.x API's consumer tests: `has_http_pact_between`, `has_message_pact_between`,
`has_grpc_pact_between` and the plugin ones, `new_interaction`, `execute`, and the `match_*` and `generate_*`
calls. A test that uses a plugin, gRPC's included, needs
[the plugin bridge](components-and-plugins.md#pact-plugins). Provider tests are planned, and until then are
refused by name: keep those suites on the `pact` gem, in a bundle of their own, since one bundle cannot have
both. A suite written with 1.x (`Pact.service_consumer`, `has_pact_with`) stays on the gem, or moves to the
SDK's own DSL. Any Ruby provider can switch to `janus verify` or the SDK's `Verifier` now.

## 3. Consumers: write new tests with shapes and variants

The compatibility layers run each test once, as Pact does. The variants (your code tested with a field
absent, with each status, with an empty list) come from writing tests in the Janus DSL:
[Writing a consumer test](../consumer-tests/writing-a-consumer-test.md). Both kinds of test can live in
one suite while you move, and write into the same contract.

| Pact matcher | Janus shape |
|---|---|
| `like(42)`, `integer(42)` | `integer(42)` |
| `decimal(1.5)` / `number(1.5)` | `decimal(1.5)` / `number(1.5)` |
| `string("x")`, `like("x")` | `string("x")` |
| `boolean(true)` | `boolean(true)` |
| `regex("^\\d+$", "1")` | `regex(/^\d+$/, "1")`, anchored yourself |
| `datetime(fmt, ex)`, `timestamp`, `date`, `time` | `datetime(ex, fmt)`, `date(ex, fmt)`, `time(ex, fmt)` |
| `eachLike(x)` / `atLeastOneLike(x)` | `eachLike(x)`, at least one by default |
| an array that may be empty (`eachLike(x, 0)`, `like([x])`) | `eachLike(x, { min: 0 })` |
| `atMostLike(x, n)` / `constrainedArrayLike(x, min, max)` | `eachLike(x, { min: 0, max: n })` / `eachLike(x, { min, max })` |
| a field that is sometimes missing (not expressible) | `optional(x)` |
| `nullValue()`, or a field that is sometimes `null` | `nullable(x)` |
| a few known values (a regex alternation) | `anyOf("A", "B")` |
| `uuid()`, `fromProviderState(...)` | `generated(string(ex), "pact:Uuid")`, `generated(ex, "pact:ProviderState", { expression })` |

## Converting a pact file

`janus upgrade` converts a v1–v4 pact into a Janus contract, and reports everything the conversion could
not carry:

```sh
janus upgrade pacts/web-app-orders-api.json --write contracts/web-app-orders-api.janus.json
```

Findings are grouped by what they mean: **LOSSY** (the contract now says less than the pact did) and
**NOTE** (worth reading, such as an example frozen as an exact value). You do not need to convert pacts
to verify them, since `janus verify` reads them directly; converting is useful to see what a pact's
interactions look like as shapes, or to start a Janus DSL test from one.

A converted pact has one variant per interaction, because one example is one variant. Growing it is the
consumer test's job.
