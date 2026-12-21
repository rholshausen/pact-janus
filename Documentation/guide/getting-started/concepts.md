# Concepts

Contract testing checks that two services agree on how they talk, without running them together.
Each side is tested on its own, against a document they share: the **contract**.

## The two sides

The **consumer** is the side that calls: a web app calling an API, or a service reading messages off a
queue. The **provider** is the side that answers, or sends the messages.

The consumer writes the contract, because it knows what it relies on. The provider then proves that
it meets it. This is consumer-driven contract testing, as in Pact.

```text
  consumer test                         provider verification
 ┌───────────────┐   contract file   ┌────────────────────────┐
 │ your client   │ ───────────────▶  │ janus verify, or your  │
 │ vs. a mock    │  *.janus.json     │ provider test, replays │
 └───────────────┘                   │ each variant at the    │
                                     │ running provider       │
                                     └────────────────────────┘
```

## Interactions

An **interaction** is one exchange the consumer relies on: a request and its response, or a message.
It has a description ("get an order"), the **provider states** it needs ("an order exists"), and the
parts of the exchange: method, path, query, headers and body for HTTP; metadata and body for a message.

## Shapes

Each part of an interaction is described by a **shape**: what values the consumer accepts there. A
plain value means exactly that value. A helper widens it:

```ts
body: {
  id: integer(42),                                   // any integer; 42 is the example
  status: anyOf("PENDING", "SHIPPED"),               // one of these two
  shippedAt: optional(datetime("2026-07-30T10:00:00Z")),  // may be absent
  items: eachLike({ sku: string("SKU-1") }),         // one or more elements like this
}
```

The example values are what the mock server sends your client. The shape is what the provider is
held to. [Shapes](../consumer-tests/shapes.md) lists every helper.

## Variants

Some shapes declare a choice: `optional` (present or absent), `anyOf` (each value), `oneOf` (each
alternative), `eachLike` (one element or more), `nullable` (a value or `null`). Each choice is a
**dimension**, and each combination of choices is a **variant**.

Your consumer test runs once per variant the engine selects, each time against a mock serving that
variant. If you say a field is optional, your code is tested with it missing. That is the point: a
declared variation is a promise to handle it. See [Variants](../consumer-tests/variants.md).

## The contract

When every variant has passed, the engine writes the **contract**, a JSON file named
`<consumer>-<provider>.janus.json`. It records each interaction's shapes and every variant that was
exercised, with the example values each one used. It is the file you share with the provider, directly
or through a [Pact Broker](../sharing/pact-broker.md).

A contract is not a v4 pact file, though Janus reads those too. See
[The contract file](../consumer-tests/contract-files.md).

## Verification

**Verification** replays each recorded variant against the real provider and checks each response
against the shapes. Before each one it sets up the variant's provider states, through a state
endpoint the provider already has, a handler in the provider's test code, or a hook. See
[Verifying with the CLI](../provider-tests/verifying-with-the-cli.md).

## Provider shapes and the check

Verification can only check what consumers recorded. A **provider shape** says what the provider may
send, recorded from the provider's own tests or derived from its OpenAPI or AsyncAPI document.
`janus check` compares each consumer's contract with it: if the provider may send a status no
consumer handles, or a list that may be empty where every consumer assumed one item, it says so before
anyone deploys. See [Can I deploy? janus check](../sharing/janus-check.md).

## The engine

All matching, variant selection and contract writing is done by one engine, `janus-engine`. The SDKs
are thin: they turn your test's calls into requests to the engine and its answers into test results.
An SDK downloads the engine release it is pinned to the first time it runs. The `janus` CLI contains
the same engine.

## Components and hooks

Everything that knows about a protocol or a format is a **component**: HTTP, JSON, XML, YAML, form and
multipart bodies are built-in components. You can add others, such as CSV or protobuf, by declaring
them. See [Components and plugins](../more/components-and-plugins.md).

**Hooks** are the provider's own code run at fixed points of a verification: setting up provider
states, adding an auth token to each request, producing a message. They are declared in a
configuration file, `verifier.janus.yaml`. See [Hooks](../provider-tests/hooks.md).

## If you know Pact

| Pact | Pact Janus |
|---|---|
| pact file (`.json`, specification v1–v4) | contract (`.janus.json`); pact files are still read |
| matchers (`like`, `eachLike`, `regex`, …) | shapes (`integer`, `eachLike`, `regex`, …) |
| one example per interaction | one run per variant |
| state change URL, state handlers | `state-setup` hooks: a URL, a handler in your test, a script |
| request filters | `before-request` hooks |
| message provider handlers | `produce-message` hooks, or message producers in your test |
| plugins | components; today's plugins run through a bridge |
| `can-i-deploy` over verification results | `janus check` over verification results and provider shapes |
