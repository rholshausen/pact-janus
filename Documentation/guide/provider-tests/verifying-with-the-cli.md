# Verifying with the CLI

`janus verify` replays contracts against a running provider and checks every response. It verifies
Janus contracts and v1 to v4 pact files alike, so a provider can switch to it before any of its consumers
change anything.

It works with a provider written in any language. If your provider is in TypeScript, Java, Rust or Ruby, you
can also verify from its own test suite: see [Verifying in a test](verifying-in-a-test.md).

## A first run

Start your provider, then point `janus verify` at it and at the contracts:

```sh
janus verify contracts/ --provider-url http://localhost:8080
```

Contracts and pacts can be named as files or directories, and mixed. Each interaction is set up and
replayed; a contract's interactions are replayed once per recorded variant:

```text
Verifying 1 interaction in 1 document [janus-contract/1] against order-service

  ok      a request for an order [base]
          given an order exists
  ok      a request for an order [response.body.items#cardinality=min+1]
          given an order exists
  ok      a request for an order [response.body.status#value=SHIPPED]
          given an order exists

VERIFIED: 3 verified, 0 failed (3 variants across 1 interaction)
```

A failure names what differed, by its path:

```text
  FAILED  a request for an order
          given an order exists
          $.response.body.status: Expected 'SHIPPED' to equal 'DELIVERED'
```

The exit code is part of the interface:

| Exit | Meaning |
|---|---|
| `0` | everything verified (or a filtered run in which nothing failed) |
| `1` | the provider failed verification, or the run was stopped |
| `2` | the command could not run: a bad option, a file that is not a contract, a broker that could not be reached |

## Provider states

Most interactions need the provider to be in some state first: "an order exists". If your provider already
has a Pact state-change endpoint, name it:

```sh
janus verify contracts/ --provider-url http://localhost:8080 \
  --state-change-url http://localhost:8080/_pact/provider-states
```

Each state is POSTed to it as Pact sends it, `{"state": "...", "params": {...}, "action": "setup"}`, before
each variant. `--state-change-teardown` also sends `"action": "teardown"` after it, and
`--state-change-as-query` sends the state as query parameters instead of a body.

A state that nothing sets up is a warning, and the interaction runs anyway, as in pact-js. Use
`--unhandled-states fail` to fail it instead. [Provider states](provider-states.md) has the details,
including how a provider says it *cannot* reach a state.

## Authentication and other request changes

A contract never carries the consumer's credentials (they are [redacted](../consumer-tests/contract-files.md#credentials-are-not-recorded)),
so the provider supplies its own. The simplest way is a header on every request:

```sh
janus verify contracts/ --provider-url http://localhost:8080 -H "Authorization=Bearer $TOKEN"
```

For anything more (fetching a token once per run, signing each request), use a configuration file with
hooks: see [Hooks and verifier.janus.yaml](hooks.md).

```sh
janus verify contracts/ --provider-url http://localhost:8080 --config verifier.janus.yaml
```

## Choosing what to verify

| Option | Verifies only |
|---|---|
| `--filter-description <regex>` | interactions whose description the expression is found in |
| `--filter-state <regex>` | interactions with a provider state whose name it is found in |
| `--filter-no-state` | interactions with no provider state |
| `-c, --filter-consumer <name>` | that consumer's contracts (repeatable) |
| `--variant <id>` | that variant (repeatable); see [Variants](../consumer-tests/variants.md#names) |

A run that left anything out is reported as **filtered**, never as verified, and its results are never
published to a broker. `--exit-on-first-error` stops at the first failure.

## Reaching the provider

`--provider-url` is the base URL; `--base-path` puts a path in front of every request. The rest of the
connection options are those of today's `pact_verifier_cli`:

| Option | What it does |
|---|---|
| `--request-timeout <ms>`, `--connect-timeout <ms>` | timeouts (the request timeout defaults to 5 seconds) |
| `--ca-cert <pem>` | trust these CAs as well as the system's |
| `--client-cert <pem>`, `--client-key <pem>` | present a client certificate (mutual TLS) |
| `--disable-ssl-verification` | accept any certificate |
| `--proxy <url>`, `--no-proxy <hosts>` | a proxy; without them, `HTTPS_PROXY`, `HTTP_PROXY` and `NO_PROXY` are read |
| `--http-version 1.1\|2\|negotiate` | which HTTP versions to speak |
| `--hostname`, `--port` | instead of `--provider-url` |

Most options can also be set by the environment variables today's verifier reads, such as
`PACT_PROVIDER_STATE_CHANGE_URL`; `janus verify --help` lists them.

## Messages

A message is verified by asking the provider for it. By default, `janus verify` POSTs Pact's message
request (the description and provider states) to the provider URL, as today's verifier does, and checks
the message it answers with. `--transports message:8081/messages` sends those requests to another port and
path. [Verifying messages](verifying-messages.md) covers producing messages from your own code instead.

## Output for machines

`--output json` prints only the run's summary document: every interaction and variant, its status and its
mismatches. Save it to pass to [`janus check`](../sharing/janus-check.md):

```sh
janus verify contracts/ --provider-url http://localhost:8080 --output json > verification.json
```

## When it fails

`--explain-failures` prints, for each failing variant, the plan the engine ran with the value it saw at
each step. See [Debugging a failure](../more/debugging.md).

## Fetching contracts from a broker

`--broker-url` fetches the contracts to verify from a Pact Broker, by consumer version selectors, with
pending and work-in-progress pacts, and `--publish` publishes the results back. See
[Using a Pact Broker](../sharing/pact-broker.md).

## Moving from pact_verifier_cli

`janus verify` takes today's option spellings and environment variables wherever they mean what they did.
The [verifier migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/verifier-migration.md)
map every option of `pact_verifier_cli`, and every difference in behaviour.
