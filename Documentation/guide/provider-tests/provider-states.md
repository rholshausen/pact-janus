# Provider states

A provider state is a precondition an interaction needs: "an order exists", "the user is locked out".
The consumer names it with `given`, and the provider sets it up before the interaction is replayed.

## What the provider receives

Each state has a name and parameters. For a Janus contract the parameters can depend on the variant
([Variants](../consumer-tests/variants.md#provider-states-that-follow-the-variant)), and the contract
records the resolved values for each variant. So when the variant without a shipping date is replayed,
the state handler is asked for:

```json
{ "state": "an order exists", "params": { "id": "42", "status": "PENDING", "shipped": false, "items": 1 }, "action": "setup" }
```

and for the shipped variant, `"status": "SHIPPED", "shipped": true`. The handler needs to know nothing about
variants: it sets up the order it is asked for.

Setup runs **before every variant**, even when two variants in a row ask for the same parameters, because
the previous exchange may have changed the state.

## Three ways to set a state up

| Where your setup code lives | Use |
|---|---|
| an HTTP endpoint on the provider (Pact's state-change URL) | `janus verify --state-change-url <url>`, or an `http` hook with `format: pact-state-change` |
| your provider's test code (TypeScript, Java, Rust, Ruby) | a state handler on the SDK's `Verifier` ([Verifying in a test](verifying-in-a-test.md)) |
| a script or a command | a `script` or `exec` hook ([Hooks](hooks.md)) |

An existing Pact state-change endpoint keeps working unchanged: it receives exactly the document it
receives from today's verifier.

## Returning values

A state handler may return values, such as the id of the record it just created. The verifier makes them
available to the request it is about to send: a path generated with `pact:ProviderState` and the expression
`/orders/${id}` is sent with the id the handler returned. See
[Values generated fresh](../consumer-tests/shapes.md#values-generated-fresh).

A state-change endpoint returns them as a JSON object body: `{"id": 1234}`, as with today's verifier.

## "I cannot set that up"

Sometimes a provider cannot produce what a state asks for: a shipped order without a shipping date, say.
That is not a broken handler. It is a finding about the contract, and its remedy is a contract change, not
a code fix. The provider says so by answering:

| From | Answer |
|---|---|
| a state-change endpoint | `200` with the body `{"outcome": "unsupported", "error": {"message": "a shipped order always has a shipping date"}}` |
| a TypeScript handler | `throw new StateUnsupportedError("…")` |
| a Java handler | `throw new StateUnsupportedException("…")` |
| a Rust handler | return `Err(StateUnsupported::new("…"))` |
| a Ruby handler | `raise PactJanus::StateUnsupportedError, "…"` |

The variant is then reported as **state unavailable**, with the reason, separately from failures. The
consumer can [exclude](../consumer-tests/variants.md#excluding-combinations-that-cannot-happen) the
combination with that reason.

Any other error from a handler (a `500` from an endpoint, an exception) is a failed setup, and fails that
variant.

## A state nothing handles

When no handler or hook sets up a state, the run warns (`state-unhandled`) and replays the interaction
anyway, as pact-js does: many states need no setup. To fail such interactions instead, as pact-jvm does:

```sh
janus verify ... --unhandled-states fail
```

or `options: { "unhandled-states": "fail" }` on an SDK's `Verifier`.

## Teardown

To undo a state after each variant, add `--state-change-teardown` (an endpoint), a `state-teardown` hook,
or a teardown function beside a handler. Teardown runs even when the exchange failed.
