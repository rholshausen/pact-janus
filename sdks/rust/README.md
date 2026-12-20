# Pact Janus for Rust

Contract tests for Rust, on the Pact Janus engine. A consumer test describes what it needs from a
provider as **shapes** (an `integer`, an `optional` member, a list `each_like` an element), runs its own
client against a mock once per variant those shapes allow, and records a contract. A provider test
verifies that contract against the running provider. The matching, the variants and the contract are
the engine's: `pact_janus` is a thin layer that speaks the engine's protocol, with no matching logic of
its own.

The SDK incubates in this repository and graduates into pact-reference, beside `pact_consumer`
([ADR 0124](../../Documentation/decisions/0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md)).
Until then it is released here, not on crates.io.

| Crate | What it is |
|---|---|
| `pact_janus` | The SDK: the DSL, `Janus`, the `Verifier` and the `ShapeRecorder` |
| `pact_janus_consumer` | pact_consumer's builders and patterns, ported onto the engine, as the library `pact_consumer` |
| `pact_janus_verifier` | pact_verifier's provider API, over the SDK's `Verifier`, as the library `pact_verifier` |

## Installing it

Cargo depends on it through its release's tag:

```bash
cargo add --dev pact_janus --git https://github.com/rholshausen/pact-janus --tag rust-sdk/v<version>
```

which writes `pact_janus = { git = "https://github.com/rholshausen/pact-janus", tag =
"rust-sdk/v<version>" }` under `[dev-dependencies]`
([ADR 0128](../../Documentation/decisions/0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)).
The release also carries `pact_janus-<version>.crate`, for a build that vendors its dependencies. The
[releases page](https://github.com/rholshausen/pact-janus/releases) lists the versions; each release
has a `SHA256SUMS` and build attestations (`gh attestation verify <file> --repo rholshausen/pact-janus`).
The crate builds with no C toolchain.

### The engine

The crate does not link the engine. It runs `janus-engine`, the release its version pins, which it
downloads on first use and refuses unless the file's SHA-256 is the pinned one. It never looks on the
`PATH`.

| Variable | What it does |
|---|---|
| `JANUS_ENGINE` | The `janus-engine` executable to run instead (`Config::subprocess` names one in code) |
| `JANUS_ENGINE_CACHE` | Where downloaded engines are kept (default: `pact-janus/engines` in the user's cache directory) |
| `JANUS_ENGINE_MIRROR` | A server to download the engine from instead of GitHub |

A CI job that cannot reach GitHub at test time caches `JANUS_ENGINE_CACHE`, or names an engine it
fetched earlier with `JANUS_ENGINE`.

## A consumer test

A test file's tests share one `Janus`, which is finalised when the test process exits:

```rust
use std::sync::LazyLock;

use pact_janus::{Janus, shapes::*, template};

static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());

#[test]
fn reads_an_order() -> Result<(), pact_janus::Error> {
  let get_order = JANUS
    .interaction("get an order")
    .given_with("an order exists", [("id", "42")])
    .request(|r| r.method("GET").path("/orders/42").header("Accept", "application/json"))
    .response(|r| {
      r.status(200).body(template!({
        "id": integer(42),
        "status": any_of(["PENDING", "SHIPPED"]),
        "shippedAt": optional(datetime("2026-07-30T10:00:00Z")),
        "items": each_like(template!({ "sku": string("SKU-1"), "quantity": integer(1) })),
      }))
    });
  JANUS.execute(&get_order, |mock, _variant| -> Result<(), Box<dyn std::error::Error>> {
    let order = OrdersClient::new(mock.url()).order(42)?;
    assert_eq!(order.id, 42);
    Ok(())
  })
}
```

`execute` runs the closure once for each **variant** the engine selects from the shapes: here with
`shippedAt` present and absent, and with each `status`. Plain values are compared exactly, and
`template!` is the document literal, keeping members in the order written. A variant whose closure
returns an `Err` or panics, or whose request the mock did not match, fails the test, the others still
run, and the engine then withholds the contract. When the process exits, `finalise_at_exit` finalises
the session, and the engine writes `contracts/web-app-orders-api.janus.json` under the working
directory, merging the interactions of every test binary that records the same consumer and provider;
a withheld contract fails the run. Under `#[tokio::test]`, `execute_async` awaits an async closure.

A message is described the same way, with `JANUS.message(description).contents(|m| m.metadata(..)
.body(..))`, and `execute` hands the closure each variant's message. A body in another format is
`content(media_type, document)`: [`STYLE.md`](STYLE.md#builder-ergonomics) shows a multipart message.

## A provider test

```rust
use pact_janus::{Source, Verifier};
use serde_json::{Map, Value, json};

#[test]
fn satisfies_its_consumers() -> Result<(), pact_janus::Error> {
  let result = Verifier::new("http://127.0.0.1:8080", Source::pacts(["contracts/web-app-orders-api.janus.json"]))
    .state("an order exists", |params: Map<String, Value>| json!({ "id": params["id"] }))
    .verify()?;
  assert_eq!(result.status, "verified");
  Ok(())
}
```

`verify` runs one verification of every interaction and variant the contracts record, calling the
test's state handlers, request filters (`request_filter`) and message producers (`message`, which
returns a `ProducedMessage`) as it goes, and prints the engine's report. It returns the result when
everything verified, and `Error::VerificationFailed` naming each mismatch otherwise. `verify_async`
leaves the test's runtime free for a provider served on it. `Source::broker` fetches the contracts from
a Pact Broker, by its consumer version selectors, and the run's `options` can ask for the results to be
published there. It reads today's v1–v4 pact files too.

## Moving from pact_consumer and pact_verifier

A suite written with pact-reference's crates moves by renaming its dependencies, and changes no source:

```toml
[dev-dependencies]
pact_consumer = { package = "pact_janus_consumer", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
pact_verifier = { package = "pact_janus_verifier", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

[`consumer-test-migration.md`](../../Documentation/consumer-test-migration.md#pact_consumer-rust) and
[`provider-test-migration.md`](../../Documentation/provider-test-migration.md#pact_verifier-rust) give
each builder and option's verdict: kept, adapted or dropped. The facades use `pact_models`, which
builds Oniguruma from C, as pact_consumer did; `pact_janus` alone does not.

## Logging

With a `tracing` subscriber installed, the engine's events are re-emitted under the target
`pact_janus::engine`, and its level follows the subscriber's, unless `RUST_LOG` is set. Without one,
the engine's standard error is inherited at `warn`. While a test runs, each request the mock could not
match is logged under `pact_janus` at `warn`, with its mismatches.

## More

- [The user guide](../../Documentation/guide/README.md), with every example in this SDK's language
  beside the others: consumer tests, variants, messages, provider verification, the Pact Broker.
- [`STYLE.md`](STYLE.md): how this SDK spells each primitive, its errors, test-framework integration,
  verification and packaging, and where it deviates from the specification.
- [The behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json),
  which every Janus SDK implements, and [the conformance suite](../../conformance/README.md) that holds
  them to it ([ADR 0017](../../Documentation/decisions/0017-sdk-conformance-is-suite-passing-not-prose-matching.md)).
- [`CHANGELOG.md`](CHANGELOG.md), written from change files at each release.

## Developing it

`sdks/rust/` is a Cargo workspace of its own, depending on nothing in the engine's:

```bash
cargo test --workspace                     # the conformance suite included
cargo clippy --workspace --all-targets
cargo fmt --all
```

The conformance suite runs against `JANUS_ENGINE`, or builds this tree's `janus-engine` when it is not
set. The facades' tests run against `JANUS_ENGINE`, else the pinned release, which may predate what
they need. `src/generated/` is generated from the protocol's schemas and never edited: `cargo run -p
pact_janus_bindings -- generate --only rust` from the repository's root. A change to what the DSL does
starts in the behavioural specification. Every source file belongs to a layer in
[`thinness.json`](thinness.json), and `cargo run -p pact_janus_thinness -- check` holds the
hand-written layers to their budgets. `cd plugin-tests && cargo test` runs the facade against the real
pact plugins when `JANUS_PLUGIN_BRIDGE` and `PACT_PLUGIN_DIR` are set.
