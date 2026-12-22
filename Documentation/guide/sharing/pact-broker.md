# Using a Pact Broker

A [Pact Broker](https://docs.pact.io/pact_broker) stores contracts and verification results by
application version, and answers "can I deploy?" from them. Pact Janus works with the Pact Broker you run
today: it publishes contracts, fetches them to verify, and publishes verification results, through the
broker's existing API.

## Publishing contracts (consumer side)

After the consumer tests pass, publish the contracts for the consumer's version, from CI:

```sh
janus publish contracts/ \
  --consumer-app-version "$GIT_COMMIT" --branch "$GIT_BRANCH" \
  --broker-base-url "$PACT_BROKER_BASE_URL" --broker-token "$PACT_BROKER_TOKEN"
```

`janus publish` takes the same options as `pact-broker publish`: `--tag` (repeatable), `--build-url`, and
`--broker-username`/`--broker-password` for basic authentication. It reads `PACT_BROKER_BASE_URL`,
`PACT_BROKER_TOKEN`, `PACT_BROKER_USERNAME` and `PACT_BROKER_PASSWORD` too.

It publishes Janus contracts and v1–v4 pact files alike. Any Pact Broker accepts a Janus contract: it is
published as the broker's `pact` specification, and as `janus` to a broker that says it stores those.

> **Move the provider to Pact Janus first.** The broker also serves the contract to a provider that still
> uses today's verifier, which can pass it without checking it, and publish that as a success. See
> [Moving from Pact](../more/moving-from-pact.md#2-consumers-run-your-existing-tests-on-the-engine).

## Verifying from the broker (provider side)

```sh
janus verify --provider-url http://localhost:8080 \
  --broker-url "$PACT_BROKER_BASE_URL" --token "$PACT_BROKER_TOKEN" \
  --provider-name orders-api \
  --consumer-version-selectors '{"mainBranch": true}' \
  --consumer-version-selectors '{"deployedOrReleased": true}' \
  --enable-pending --include-wip-pacts-since 2026-01-01 \
  --provider-version "$GIT_COMMIT" --provider-branch "$GIT_BRANCH" \
  --publish
```

| Option | What it does |
|---|---|
| `--broker-url`, `--provider-name` | which broker, and whose pacts to fetch |
| `--consumer-version-selectors <json>` | which consumer versions, as the broker reads [selectors](https://docs.pact.io/pact_broker/advanced_topics/consumer_version_selectors); repeatable |
| `--consumer-version-tags <a,b>` | the latest pact for each tag, instead of selectors |
| `--enable-pending` | ask the broker which pacts are [pending](https://docs.pact.io/pact_broker/advanced_topics/pending_pacts): their failures are reported, and do not fail the run |
| `--include-wip-pacts-since <date>` | also verify [work-in-progress pacts](https://docs.pact.io/pact_broker/advanced_topics/wip_pacts) published since then |
| `--provider-version`, `--provider-branch`, `--provider-tags` | the provider version being verified |
| `--publish` | publish each pact's verification result to the broker |
| `--build-url` | the CI build, recorded with each result |
| `--user`/`--password`, or `--token` | the broker's credentials (`PACT_BROKER_USERNAME`, `PACT_BROKER_PASSWORD`, `PACT_BROKER_TOKEN`) |
| `--ignore-no-pacts-error` | pass when the broker selects nothing |

These are `pact_verifier_cli`'s spellings, so an existing CI job changes only its command name. A run that
was filtered (by `--filter-*` or `--variant`) never publishes results.

`--url <pact-url>` verifies one pact by its URL, and `--webhook-callback-url` the pact a broker webhook
named; results are published when a broker served the pact.

### From a test

An SDK's `Verifier` takes the same source as a document. In TypeScript:

```ts
await new Verifier({
  providerUrl: url,
  broker: {
    broker: { url: process.env.PACT_BROKER_BASE_URL!, auth: { kind: "bearer", token: process.env.PACT_BROKER_TOKEN! } },
    provider: "orders-api",
    "consumer-version-selectors": [{ mainBranch: true }, { deployedOrReleased: true }],
    "include-pending": true,
    "include-wip-since": "2026-01-01",
    "provider-branch": process.env.GIT_BRANCH,
  },
  options: { publish: { "provider-version": process.env.GIT_COMMIT!, branch: process.env.GIT_BRANCH } },
}).verify();
```

`auth` is `{ kind: "bearer", token }` or `{ kind: "basic", username, password }`. In Java it is
`withBroker(Map)` and `withOptions(Map)`; in Rust, `Source::broker(json!({ ... }))` and `.options(json!({ ... }))`;
in Ruby, `broker: { ... }` and `options: { ... }`, all with the same members. The SDK reads no environment variable for these: pass what you want sent.

## Can I deploy?

Verification results published by Pact Janus are ordinary verification results, so the broker's
`can-i-deploy` works as it does today.

Verification can only say that the contracts recorded so far are met. To know what a provider may send
that no consumer has tested, publish a [provider shape](provider-shapes.md) and use
[`janus check`](janus-check.md).

## Provider shapes and the broker

`janus publish shapes/ --provider-app-version "$GIT_COMMIT" ...` publishes provider shapes, and
`janus check --broker-url ...` checks contracts against the shapes providers published. Both need a broker
that stores provider shapes, which today's Pact Broker does not yet do: the changes are being proposed to
the Pact Broker project. Until then, keep provider shapes as files and pass them to `janus check`
directly.
