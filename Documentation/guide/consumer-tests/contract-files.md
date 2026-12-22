# The contract file

A consumer suite produces one contract per consumer and provider pair:
`contracts/<consumer>-<provider>.janus.json`.

## What is in it

A contract is a JSON document (`"$format": "janus-contract/1"`) with the consumer's and provider's names
and a list of interactions. Each interaction records:

- its description, its provider states, and its transport (`http`, or a message);
- the **shape** of each part, as the engine compiled it from your test;
- the **variants** that were exercised: each one's id, its choices, its provider-state parameters, and
  the concrete values the mock served or received.

It is meant to be readable, and to diff well in review. To see how the engine will check an interaction,
print its plan:

```sh
janus explain contracts/web-app-orders-api.janus.json --description "get an order"
```

A contract is not a Pact specification v4 file. Pact Janus reads v1 to v4 pact files wherever it reads
contracts, and `janus upgrade` converts one into a contract, but the contract format is its own.

## When it is written

The engine writes the file when the suite is **finalised**, after its last test (see
[Test frameworks](test-frameworks.md)). It writes it only if every variant of every interaction passed.

If any variant failed, or an interaction was refused, the contract is **withheld**: nothing is written,
and finalising fails the suite naming each interaction and variant that did not pass. A consumer whose
code does not handle what it declared has nothing to publish.

## Several test files, one contract

Test files that record the same consumer and provider write into the same file: each one's interactions
are **merged** into what the file holds, under a file lock, so parallel workers are safe. Interactions are
written in a stable order, so the file is the same whatever order the tests ran in.

Two test files that record the **same interaction differently** (same description and provider states,
different shapes) are a conflict: the second to finish fails with `contract-conflict`, and the file keeps
the first one's.

Because merging keeps whatever the file already held, an interaction you deleted from your tests stays in
the contract until the file is removed. **Clear the contract directory before a test run**, as you would a
pact directory today. To replace the file rather than merge into it, set `overwriteContract: true`
(TypeScript), `withContractOverwrite(true)` (Java), `overwrite_contract(true)` (Rust) or
`overwrite_contract: true` (Ruby); that only makes sense when a single test file records the pair.

## Where it is written

| SDK | Default | Option |
|---|---|---|
| TypeScript | `contracts/` under the working directory | `contractDir` |
| Java | `contracts/` under the working directory | `JanusOptions.withContractDirectory(Path)` |
| Rust | `contracts/` under the working directory (the crate's directory under `cargo test`) | `Config::contract_dir` |
| Ruby | `contracts/` under the working directory | `contract_dir:` |

## Credentials are not recorded

The mock records what your client sent, and some of that is secret. The value of the `Authorization`,
`Proxy-Authorization` and `Cookie` request headers, and of the `Set-Cookie` response header, is recorded as
`"[redacted]"`, and the contract lists each redacted member under `redacted`. Nothing that reports on the
run repeats a redacted value either.

To redact more, or to keep a value that is not secret (a fixed test token the provider's test environment
accepts), use the `redaction` option:

```ts
useJanus({
  consumer: "web-app",
  provider: "orders-api",
  redaction: { add: ["request.headers.x-api-key", "request.body.password"], keep: ["request.headers.authorization"] },
});
```

In Java, `JanusOptions.withRedacted(List)` and `withKept(List)`; in Rust, `Config::redaction(json!({ ... }))`;
in Ruby, `redaction: { add: [...], keep: [...] }`.

When the provider verifies a contract with redacted request headers, it supplies its own credentials,
with a `before-request` hook or a request filter (see [Hooks](../provider-tests/hooks.md)).

## What to do with it

- **Give it to the provider.** Commit it where the provider's build can read it, or publish it to a Pact
  Broker with `janus publish` (see [Using a Pact Broker](../sharing/pact-broker.md)).
- **Do not edit it by hand.** It is the record of what your tests exercised. Change the test and run it
  again.
- **Do commit or publish it from CI**, from the commit that produced it, so its version means something.
