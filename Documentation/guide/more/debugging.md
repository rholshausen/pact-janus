# Debugging a failure

## A consumer test failed

A consumer test fails when a variant's closure throws, or when the mock received a request the interaction
does not describe. The failure names each failed variant by its label (`shippedAt=absent`), with the
closure's error or the engine's mismatches.

- **The closure threw.** Your code did not cope with that variant's response. Run the variant's response
  through your code by hand: the label says which choices it made (a member absent, a different `anyOf`
  value, a list of two). Either fix the code, or, if the provider can never send that, narrow the shape or
  [exclude](../consumer-tests/variants.md#excluding-combinations-that-cannot-happen) the combination.
- **The request did not match.** While the test runs, each request the mock could not match is logged
  with its mismatches, under the test that sent it:

  ```text
  pact-janus: 'get an order' [shippedAt=absent [response.body…]]: the request did not match
  ```

  followed by each mismatch, by its path. At `debug` level, every matched request is logged too.
- **The mock was never called.** The result says `exercised: false`: the closure did not send the request,
  perhaps because it used another base URL than `mock.url`.

Raise the log level to see more: `logLevel: "debug"` (TypeScript), the `io.pact.janus.engine` logger
(Java), your `tracing` subscriber (Rust), `logger: Logger.new($stderr)` (Ruby), or `RUST_LOG=debug` for any of them.

## A verification failed

`janus verify` names each mismatch by its path:

```text
  FAILED  a request for an order
          given an order exists
          $.response.body.status: Expected 'SHIPPED' to equal 'DELIVERED'
```

### See the plan that ran

`--explain-failures` prints, for each failing variant, the **plan** the engine ran, with the value it saw
at each step and each step's result:

```sh
janus verify contracts/ --provider-url http://localhost:8080 --explain-failures
```

```text
  --- executed plan: a request for an order ---
  (
    :response (
      :status (
        %match:equality (
          $.response.status => 200,
          200
        ) => BOOL(true)
      ) => BOOL(true),
      ...
        :"$.status" (
          %match:equality (
            $.response.body.status => 'SHIPPED',
            'DELIVERED'
          ) => ERROR(Expected 'SHIPPED' to equal 'DELIVERED')
        ) => BOOL(false)
      ) => BOOL(false)
    ) => BOOL(false)
  )
```

Each `%action` is one check, `$.path => value` is what the provider sent there, and `=> ...` after a step is
its result. A value that was not sent at all is written `ABSENT`.

### See the plan without running it

`janus explain` prints the plan for one interaction of a contract or pact, without a provider:

```sh
janus explain contracts/web-app-orders-api.janus.json --description "get an order"
janus explain contracts/web-app-orders-api.janus.json --index 0 --variant 'response.body.shippedAt#presence=absent'
```

`--description` chooses an interaction by its description (exactly, or else the one containing it), and
lists the candidates when it matches several; `--index` by position. `--plan` prints the plan as JSON, and
`--executed values.json` runs it against values you supply, as a path-to-value JSON object.

### Replay one variant

`--variant <id>` replays only that variant, and `--filter-description` only matching interactions. Both
make the run `filtered`, so nothing is published.

### Common causes

| Symptom | Likely cause |
|---|---|
| `401` or `403` on every request | the contract's credentials are redacted: add a header (`-H`), a `before-request` hook or a request filter ([Hooks](../provider-tests/hooks.md)) |
| a `state-unhandled` warning, then a `404` | nothing set up the provider state: add `--state-change-url`, a state handler or a `state-setup` hook |
| `state-setup: errored` | the state endpoint was unreachable or answered an error |
| a header that differs only by `; charset=utf-8` | the consumer's shape compares the header exactly: it should use a `regex` |
| `component-unavailable` before anything runs | a contract needs a component the run did not declare ([Components](components-and-plugins.md)) |
| `variant-not-found` | `--variant` named an id no contract records |

## The CLI's own errors

An error names what failed and its root cause. `--error-chain` prints every layer in between, and
`--log-level trace` shows every message the CLI exchanges with the engine (with credentials redacted).
