# Variants

A shape that allows a choice is a promise that your code handles every option. Pact Janus keeps that
promise honest by running your test once per **variant**: a combination of choices, served by the mock
as a concrete response.

## Where variants come from

Each of these shapes adds a **dimension**, a choice with named **points**:

| Shape | Points | Default (the base variant) |
|---|---|---|
| `optional(x)` | `present`, `absent` | `present` |
| `nullable(x)` | `non-null`, `null` | `non-null` |
| `anyOf(a, b, c)` | `a`, `b`, `c` | the first |
| `oneOf("type", { card, invoice })` | `card`, `invoice` | the first, alphabetically |
| `eachLike(e)` (at least one) | `min` (1 element), `min+1` (2) | `min` |
| `eachLike(e, { min: 0 })` | `min` (empty), `min+1` (1 element) | `min+1` |
| `eachLike(e, { min: 2, max: 5 })` | `min` (2), `min+1` (3), `max` (5) | `min` |

Plain values and the value shapes (`integer`, `string`, `regex`, …) add no dimension: any value of the
kind is as good as any other, so the example is enough.

Dimensions nest. Members inside an `optional` object only vary when it is present, and an alternative's
members only vary in that alternative's variants. Members inside an `eachLike` element vary together
across every element.

The **base variant** puts every dimension at its default: the response your examples describe.

## Which variants run

The engine selects variants, the same way every time:

- If there are **8 combinations or fewer**, it runs them all.
- Otherwise it runs a **pairwise** selection: every point of every dimension appears, and so does every
  pair of points from two different dimensions. Problems usually come from one choice, or from two
  interacting, so this finds most of what running everything would, in far fewer runs.

The base variant always runs first. For example, a response with a three-value `anyOf`, an `optional`, a
two-alternative `oneOf` and an `eachLike` has 3 × 2 × 2 × 2 = 24 combinations, and pairwise selection
covers them in 8 runs.

An interaction that would need **more than 50 variants** is refused (`variant-budget-exceeded`) rather
than quietly cut short. This almost always means an `anyOf` with many values being used as test data
rather than as a contract: narrow it, or exclude the combinations that cannot happen (below).

The selection is deterministic: the same interaction gives the same variants on every machine and every
run, and adding a dimension elsewhere does not rename the variants you had.

## Names

Each variant has an **id**, made from the points that differ from the defaults:

```text
base
response.body.shippedAt#presence=absent
response.body.items#cardinality=min+1;response.body.status#value=SHIPPED
```

and a shorter **label** for people, such as `shippedAt=absent`. Failures, logs and test names use the
label; the contract and `janus verify --variant` use the id. The closure you pass to `execute` receives
the variant, so you can tell which one is running (`variant.id`, `variant.label` in TypeScript;
`variant.id()`, `variant.label()` in Java and Rust; `variant.id`, `variant.label` in Ruby).

## Excluding combinations that cannot happen

Sometimes two choices are independent in the shape but not in reality. Here, a `SHIPPED` order always
has a shipping date, so a `SHIPPED` order without `shippedAt` will never be sent, and the provider cannot
set one up:

```ts
janus
  .interaction("get an order")
  .given("an order exists", { id: "42" })
  .exclude([["status", "SHIPPED"], ["shippedAt", "absent"]], "a shipped order always has a shipping date")
  .request({ method: "GET", path: "/orders/42" })
  .response({
    status: 200,
    body: { status: anyOf("PENDING", "SHIPPED"), shippedAt: optional(datetime("2026-07-30T10:00:00Z")) },
  });
```

```java
.exclude(List.of(Map.entry("status", "SHIPPED"), Map.entry("shippedAt", "absent")),
    "a shipped order always has a shipping date")
```

```rust
.exclude([("status", "SHIPPED"), ("shippedAt", "absent")], "a shipped order always has a shipping date")
```

```ruby
.exclude({ status: "SHIPPED", shippedAt: "absent" }, "a shipped order always has a shipping date")
```

`exclude` takes a list of `(dimension, point)` pairs and a reason, which is required. No variant with
all of those points runs. Each call adds one exclusion.

An exclusion does not narrow the contract: the provider may still send that combination, and the
contract still accepts it. It only records that the combination was not tested, and why.
[`janus check`](../sharing/janus-check.md) repeats the reason wherever that leaves something untested.

If your code really depends on the correlation (it reads `shippedAt` only for shipped orders, say),
describe it as a `oneOf` instead, so the contract says it:

```ts
body: oneOf("status", {
  PENDING: { status: "PENDING" },
  SHIPPED: { status: "SHIPPED", shippedAt: datetime("2026-07-30T10:00:00Z") },
}),
```

### Naming a dimension

A dimension is named by the path of the member it belongs to. You can use the shortest unambiguous
ending: `shippedAt`, `body.shippedAt` and `response.body.shippedAt` all name the same dimension, as long
as there is only one `shippedAt`. A name that matches nothing, or more than one dimension, is refused
when the interaction is added, with the candidates listed.

## Provider states that follow the variant

When the test runs the `shippedAt=absent` variant, the provider will have to produce an order with no
shipping date when the contract is verified. The provider state's parameters can say so, by depending on
the variant:

```ts
import { variantCases, whenVariant } from "pact-janus";

.given("an order exists", {
  id: "42",
  status: variantCases("status", { PENDING: "PENDING", SHIPPED: "SHIPPED" }),
  shipped: whenVariant("shippedAt", "present"),
  items: variantCases("items", { min: 1, "min+1": 2 }),
})
```

- `whenVariant(dimension, point)` is `true` in variants at that point, and `false` in the others.
- `variantCases(dimension, cases, default?)` takes the value of the case named by the variant's point.
  A variant at a point with no case takes the default, or leaves the parameter out if there is none.

| | TypeScript | Java (`io.pact.janus.sdk.VariantBinding`) | Rust (`pact_janus`) | Ruby (`PactJanus`) |
|---|---|---|---|---|
| true at one point | `whenVariant(d, p)` | `whenVariant(d, p)` | `when_variant(d, p)` | `PactJanus.when_variant(d, p)` |
| a value per point | `variantCases(d, { … })` | `variantCases(d, map(…))` | `variant_cases(d, [(p, v), …])` | `PactJanus.variant_cases(d, { p => v, … })` |
| with a default | `variantCases(d, { … }, x)` | `variantCases(d, map(…), x)` | `variant_cases_or(d, [ … ], x)` | `PactJanus.variant_cases(d, { … }, default: x)` |

The contract records each variant's resolved parameters, so the provider's state handler receives plain
values (`{ "id": "42", "status": "SHIPPED", "shipped": true, "items": 1 }`) and needs to know nothing about
variants. See [Provider states](../provider-tests/provider-states.md).

## Each variant as a test of its own

By default, all of an interaction's variants run inside one test, and a failure lists every variant that
failed. To have each variant reported as a test of its own:

```ts
// Vitest, or Jest from an ES module: at the top level of the test file.
await janus.variants(getOrder, async (mock, variant) => {
  const order = await new OrdersClient(mock.url).order(42);
  expect(summarise(order)).toMatch(/^Order 42: /);
});
```

```java
// JUnit 5
@TestFactory
Stream<DynamicTest> summarisesAnOrder() {
  return janus.variants(getOrder, (mock, variant) -> {
    Order order = new OrdersClient(mock.url()).order(42);
    assertTrue(order.summary().startsWith("Order 42: "));
  });
}
```

```groovy
// Spock
def "summarises an order"() {
  expect:
  janus.run(variant) { mock, v -> assert new OrdersClient(mock.url()).order(42).summary().startsWith("Order 42: ") }

  where:
  variant << janus.variants(getOrder)
}
```

```ruby
# RSpec, in the example group, or Minitest, in the test class
each_variant(get_order) do |mock, variant|
  expect(OrdersClient.new(mock.url).order(42).summary).to start_with("Order 42: ")
end
```

Each test is named by the variant's label (`base` for the base variant). See
[Test frameworks](test-frameworks.md) for which frameworks support this.

## Running a single variant

On the provider side, `janus verify --variant <id>` replays only the variants you name. A run that left
variants out is reported as `filtered`, never `verified`, and its results are not published to a broker.
