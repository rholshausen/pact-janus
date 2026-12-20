# Pact Janus for TypeScript

Contract tests for Node.js, on the Pact Janus engine. A consumer test describes what it needs from a
provider as **shapes** (an `integer`, an `optional` member, a list `eachLike` an element), runs its own
client against a mock once per variant those shapes allow, and records a contract. A provider test
verifies that contract against the running provider. The matching, the variants and the contract are
the engine's: this package is a thin layer that speaks the engine's protocol, with no matching logic of
its own.

The SDK incubates in this repository and graduates into pact-js
([ADR 0027](../../Documentation/decisions/0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md)).
Until then it is released here, not on npm.

## Installing it

Each release is a tarball on a GitHub release tagged `typescript-sdk/v<version>`, installed by its URL:

```bash
npm install --save-dev https://github.com/rholshausen/pact-janus/releases/download/typescript-sdk/v<version>/pact-janus-<version>.tgz
```

It needs Node 22.6 or later, and loads as an ES module or from CommonJS. The
[releases page](https://github.com/rholshausen/pact-janus/releases) lists the versions; each release's
notes give its exact command, and its `SHA256SUMS` and build attestations
(`gh attestation verify <file> --repo rholshausen/pact-janus`).

### The engine

The package does not bundle the engine. It runs `janus-engine`, the release its version pins, which it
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

With Vitest (`pact-janus/jest` is the same for Jest):

```ts
import { expect, it } from "vitest";
import { useJanus } from "pact-janus/vitest";
import { anyOf, datetime, eachLike, integer, optional, string } from "pact-janus";

const janus = useJanus({ consumer: "web-app", provider: "orders-api" });

const getOrder = janus
  .interaction("get an order")
  .given("an order exists", { id: "42" })
  .request({ method: "GET", path: "/orders/42", headers: { Accept: "application/json" } })
  .response({
    status: 200,
    body: {
      id: integer(42),
      status: anyOf("PENDING", "SHIPPED"),
      shippedAt: optional(datetime("2026-07-30T10:00:00Z")),
      items: eachLike({ sku: string("SKU-1"), quantity: integer(1) }),
    },
  });

it("reads an order", async () => {
  await janus.execute(getOrder, async (mock) => {
    const response = await fetch(`${mock.url}/orders/42`, { headers: { Accept: "application/json" } });
    const order = await response.json();
    expect(order.id).toBe(42);
  });
});
```

`execute` runs the closure once for each **variant** the engine selects from the shapes: here with
`shippedAt` present and absent, and with each `status`. Plain values are compared exactly. A variant
whose closure fails, or whose request the mock did not match, fails the test, and the engine then
withholds the contract. After the file's last test, `useJanus` finalises the session, and the engine
writes `contracts/web-app-orders-api.janus.json`, merging the interactions of every test file that
records the same consumer and provider. `await janus.variants(getOrder, closure)`, at a test file's top
level, makes each variant a test of its own instead.

A message is described the same way, with `janus.message(description).contents({ metadata, body })`,
and `execute` hands the closure each variant's message. A body in another format is
`content(mediaType, document)`: [`STYLE.md`](STYLE.md#builder-ergonomics) shows a multipart message.

## A provider test

```ts
import { Verifier } from "pact-janus";

const result = await new Verifier({ providerUrl: "http://127.0.0.1:8080", pacts: ["contracts/web-app-orders-api.janus.json"] })
  .state("an order exists", async ({ id }) => ({ id }))
  .verify();
```

`verify` runs one verification of every interaction and variant the contracts record, calling the
test's state handlers, request filters (`.requestFilter`) and message producers (`.message`) as it
goes, and prints the engine's report. It resolves with the result when everything verified, and rejects
with `VerificationFailedError` naming each mismatch otherwise. `broker` in place of `pacts` fetches the
contracts from a Pact Broker, by its consumer version selectors, and `options` can ask for the results
to be published there. It reads today's v1–v4 pact files too.

## Moving from pact-js

A pact-js suite moves by changing its imports:

| pact-js | Here |
|---|---|
| `@pact-foundation/pact`: `PactV3`, `PactV4`, `MatchersV3`, `MessageConsumerPact`, and its `Verifier` and `MessageProviderPact` | `pact-janus/pact` |
| `@pact-foundation/pact`'s `Verifier` alone | `pact-janus/verifier` |

The tests run as they did, on the engine. [`consumer-test-migration.md`](../../Documentation/consumer-test-migration.md#pact-js)
and [`provider-test-migration.md`](../../Documentation/provider-test-migration.md#pact-js) give each
option and matcher's verdict: kept, adapted or dropped.

## Logging

The `logLevel` option of `Janus` and `Verifier`, else `LOG_LEVEL`, else `warn`, as in pact-js. It sets
the engine's level too, unless `RUST_LOG` is set. While a test runs, each request the mock could not
match is logged with its mismatches, under the test that sent it.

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
npm ci
npm run build    # dist/, and dist/cjs/ for CommonJS
npm test         # Vitest; the conformance suite included
npm run lint
```

`npm test` builds this tree's `janus-engine` with `cargo build`, unless `JANUS_ENGINE` names one or
`JANUS_ENGINE_RELEASE=1` asks for the pinned release, which needs no Rust toolchain. `src/generated/` is
generated from the protocol's schemas and never edited: `cargo run -p pact_janus_bindings -- generate
--only typescript` from the repository's root. A change to what the DSL does starts in the behavioural
specification. Every source file belongs to a layer in [`thinness.json`](thinness.json), and
`cargo run -p pact_janus_thinness -- check` holds the hand-written layers to their budgets.
