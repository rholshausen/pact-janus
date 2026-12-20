# Pact Janus for the JVM

Contract tests for Java 17 and later, on the Pact Janus engine. A consumer test describes what it needs
from a provider as **shapes** (an `integer`, an `optional` member, a list `eachLike` an element), runs
its own client against a mock once per variant those shapes allow, and records a contract. A provider
test verifies that contract against the running provider. The matching, the variants and the contract
are the engine's: this SDK is a thin layer that speaks the engine's protocol, with no matching logic of
its own.

The SDK incubates in this repository and graduates into pact-jvm
([ADR 0027](../../Documentation/decisions/0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md)).
Until then it is released here, not on Maven Central.

| Module | What it is |
|---|---|
| `io.pact.janus:janus-sdk` | The SDK: the DSL, JUnit 5's `JanusExtension` and `JanusProviderExtension`, the `Verifier` and the `ShapeRecorder` |
| `io.pact.janus:janus-bindings` | The protocol's types, generated from its schemas; `janus-sdk` depends on it |
| `io.pact.janus:janus-facade` | pact-jvm's Java consumer DSL and JUnit 5 extension, ported onto the engine |

## Installing it

Each release is a set of jars, with Ivy descriptors and POMs, on a GitHub release tagged
`jvm-sdk/v<version>`. Gradle reads the release in place:

```kotlin
repositories {
  mavenCentral()
  ivy {
    url = uri("https://github.com/rholshausen/pact-janus/releases/download")
    patternLayout {
      artifact("jvm-sdk/v[revision]/[module]-[revision](-[classifier]).[ext]")
      ivy("jvm-sdk/v[revision]/[module]-[revision].ivy.xml")
    }
    content { includeGroup("io.pact.janus") }
  }
}

dependencies {
  testImplementation("io.pact.janus:janus-sdk:<version>")
}
```

Maven installs `janus-bindings-<version>.jar`, then `janus-sdk-<version>.jar` (and `janus-facade` if
the suite uses it), each with its POM:
`mvn install:install-file -Dfile=janus-sdk-<version>.jar -DpomFile=janus-sdk-<version>.pom`. The
[releases page](https://github.com/rholshausen/pact-janus/releases) lists the versions; each release
has a `SHA256SUMS` and build attestations (`gh attestation verify <file> --repo rholshausen/pact-janus`).

### The engine

The SDK does not bundle the engine. It runs `janus-engine`, the release its version pins, which it
downloads on first use and refuses unless the file's SHA-256 is the pinned one
([ADR 0060](../../Documentation/decisions/0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md)).
It never looks on the `PATH`.

| Variable | What it does |
|---|---|
| `JANUS_ENGINE` | The `janus-engine` executable to run instead |
| `JANUS_ENGINE_CACHE` | Where downloaded engines are kept (default: `pact-janus/engines` in the user's cache directory) |
| `JANUS_ENGINE_MIRROR` | A server to download the engine from instead of GitHub |

A CI job that cannot reach GitHub at test time caches `JANUS_ENGINE_CACHE`, or names an engine it
fetched earlier with `JANUS_ENGINE`.

## A consumer test

With JUnit 5:

```java
import static io.pact.janus.sdk.Shapes.*;

class OrdersClientTest {
  @RegisterExtension
  static final JanusExtension janus = JanusExtension.of("web-app", "orders-api");

  final Interaction getOrder = janus.interaction("get an order")
      .given("an order exists", map("id", "42"))
      .request(r -> r.method("GET").path("/orders/42").header("Accept", "application/json"))
      .response(r -> r.status(200).body(map(
          "id", integer(42),
          "status", anyOf("PENDING", "SHIPPED"),
          "shippedAt", optional(datetime("2026-07-30T10:00:00Z")),
          "items", eachLike(map("sku", string("SKU-1"), "quantity", integer(1))))));

  @Test
  void readsAnOrder() {
    janus.execute(getOrder, (mock, variant) -> {
      Order order = new OrdersClient(mock.url()).order(42);
      assertEquals(42, order.id());
    });
  }
}
```

`execute` runs the closure once for each **variant** the engine selects from the shapes: here with
`shippedAt` present and absent, and with each `status`. Plain values are compared exactly, and
`Shapes.map` is an ordered map literal (`Map.of` has no order). A variant whose closure throws, or whose
request the mock did not match, fails the test, and the engine then withholds the contract. After the
class's last test the extension finalises the session, and the engine writes
`contracts/web-app-orders-api.janus.json` under the working directory, merging the interactions of
every class that records the same consumer and provider. `janus.variants(getOrder, closure)`, returned
from a `@TestFactory`, makes each variant a test of its own instead.

Spock needs no integration: `@Shared @AutoCleanup("finalise") Janus janus = Janus.of("web-app",
"orders-api")` finalises after the specification's last feature. `where: variant <<
janus.variants(getOrder)` makes a row per variant, each run in the feature's body with
`janus.run(variant) { mock, v -> ... }`.

A message is described the same way, with `janus.message(description).contents(m -> m.metadata(..)
.body(..))`, and `execute` hands the closure each variant's message. A body in another format is
`Shapes.content(mediaType, document)`: [`STYLE.md`](STYLE.md#builder-ergonomics) shows a multipart
message.

## A provider test

```java
VerificationResult result = Verifier.forProvider("http://127.0.0.1:8080")
    .withPacts(List.of(Path.of("contracts/web-app-orders-api.janus.json")))
    .state("an order exists", params -> Map.of("id", params.get("id")))
    .verify();
```

`verify` runs one verification of every interaction and variant the contracts record, calling the
test's state handlers, request filters (`requestFilter`) and message producers (`message`) as it goes,
and prints the engine's report. It returns the result when everything verified, and throws naming each
mismatch otherwise. `withBroker` in place of `withPacts` fetches the contracts from a Pact Broker, by
its consumer version selectors, and `withOptions` can ask for the results to be published there. It
reads today's v1–v4 pact files too.

`JanusProviderExtension` makes each interaction result a dynamic test of its own, with `@State` and
`@ProvidesMessage` methods on the test class as the handlers, as pact-jvm's provider tests have.

## Moving from pact-jvm

A pact-jvm JUnit 5 consumer suite moves to `janus-facade` by replacing `au.com.dius.pact.` with
`io.pact.janus.facade.` in its imports; the facade depends on `janus-sdk`, so Gradle resolves both.
[`consumer-test-migration.md`](../../Documentation/consumer-test-migration.md#pact-jvm-junit-5) and
[`provider-test-migration.md`](../../Documentation/provider-test-migration.md#pact-jvm-junit-5) give each
annotation and DSL method's verdict: kept, adapted or dropped. JUnit 4 is not supported; its tests run
beside JUnit 5 ones on the JUnit Platform's vintage engine.

## Logging

The engine's events, and what the mock made of each request, are logged through SLF4J to
`io.pact.janus.engine`, whose level becomes the engine's, unless `RUST_LOG` is set. A request the mock
could not match is logged at `warn` with its mismatches while the test runs.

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

```bash
./gradlew build test     # JDK 17; the conformance suite included
```

The suite builds this tree's `janus-engine` with `cargo build`, unless `JANUS_ENGINE` names one or
`JANUS_ENGINE_RELEASE=1` asks for the pinned release, which needs no Rust toolchain. The `bindings`
project is generated from the protocol's schemas and never edited: `cargo run -p pact_janus_bindings --
generate --only jvm` from the repository's root. A change to what the DSL does starts in the behavioural
specification. Every source file belongs to a layer in [`thinness.json`](thinness.json), and
`cargo run -p pact_janus_thinness -- check` holds the hand-written layers to their budgets.
`./gradlew :plugin-tests:check` runs the facade against the real pact plugins when
`JANUS_PLUGIN_BRIDGE`, `PACT_PLUGIN_DIR` and `JANUS_AREA_CALCULATOR` are set.
