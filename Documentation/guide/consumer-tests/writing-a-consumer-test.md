# Writing a consumer test

This page writes a consumer test from scratch: a web app that reads orders from an `orders-api`. The
test describes the request the app sends and the response it needs, runs the app's own client against
a mock server once per variant, and writes a contract for the provider to verify.

Install the SDK for your language first ([Installation](../getting-started/installation.md)).

## The client under test

A consumer test exercises your real client code, not a hand-written request. Here is a small client in
TypeScript; the Java, Rust and Ruby versions further down assume one like it.

```ts
// src/orders.ts
export interface Order {
  id: number;
  status: "PENDING" | "SHIPPED";
  shippedAt?: string;
  items: { sku: string; quantity: number }[];
}

export class OrdersClient {
  constructor(private readonly baseUrl: string) {}

  async order(id: number): Promise<Order> {
    const response = await fetch(`${this.baseUrl}/orders/${id}`, { headers: { Accept: "application/json" } });
    if (!response.ok) throw new Error(`GET /orders/${id} answered ${response.status}`);
    return (await response.json()) as Order;
  }
}

export function summarise(order: Order): string {
  const shipped = order.shippedAt ? `shipped ${order.shippedAt.slice(0, 10)}` : "not shipped";
  return `Order ${order.id}: ${order.status}, ${order.items.length} item(s), ${shipped}`;
}
```

## TypeScript, with Vitest

```ts
// test/orders.pact.test.ts
import { expect, it } from "vitest";
import { useJanus } from "pact-janus/vitest";
import { anyOf, datetime, eachLike, integer, optional, string } from "pact-janus";
import { OrdersClient, summarise } from "../src/orders.js";

// One per test file: it starts the engine and writes the contract after the file's last test.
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

it("summarises an order", async () => {
  await janus.execute(getOrder, async (mock) => {
    const order = await new OrdersClient(mock.url).order(42);
    expect(summarise(order)).toMatch(/^Order 42: /);
  });
}, 30_000);
```

Run it as any other test: `npx vitest run`. The 30-second timeout covers the first run, which
downloads the engine. With Jest, import `useJanus` from `pact-janus/jest` instead; the rest is the
same. Other frameworks are covered in [Test frameworks](test-frameworks.md).

## Java, with JUnit 5

```java
import static io.pact.janus.sdk.Shapes.*;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.pact.janus.sdk.Interaction;
import io.pact.janus.sdk.JanusExtension;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.extension.RegisterExtension;

class OrdersClientPactTest {
  // One per test class: it writes the contract after the class's last test.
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
  void summarisesAnOrder() {
    janus.execute(getOrder, (mock, variant) -> {
      Order order = new OrdersClient(mock.url()).order(42);
      assertTrue(order.summary().startsWith("Order 42: "));
    });
  }
}
```

`Shapes.map(...)` is an ordered map literal: `Map.of` has no order, and the order you write members in
is the order the mock serves them. Run it with `./gradlew test` or `mvn test`. Spock is covered in
[Test frameworks](test-frameworks.md).

## Rust

```rust
// tests/orders_pact.rs
use std::sync::LazyLock;

use pact_janus::{Janus, shapes::*, template};

// One per test binary: it writes the contract when the test process exits.
static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());

#[test]
fn summarises_an_order() -> Result<(), pact_janus::Error> {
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
    assert!(order.summary().starts_with("Order 42: "));
    Ok(())
  })
}
```

`template!` is a JSON-like literal that keeps members in the order written. Run it with `cargo test`.
Under `#[tokio::test]`, use `execute_async` with an async closure.

## Ruby, with RSpec

```ruby
# spec/orders_client_spec.rb
require "pact_janus/rspec"
require "orders_client"

RSpec.describe OrdersClient do
  include PactJanus::Shapes

  # One per example group: it writes the contract after the group's last example.
  use_janus consumer: "web-app", provider: "orders-api"

  let(:get_order) do
    janus.interaction("get an order")
         .given("an order exists", id: "42")
         .request(method: "GET", path: "/orders/42", headers: { Accept: "application/json" })
         .response(status: 200, body: {
           id: integer(42),
           status: any_of("PENDING", "SHIPPED"),
           shippedAt: optional(datetime("2026-07-30T10:00:00Z")),
           items: each_like({ sku: string("SKU-1"), quantity: integer(1) })
         })
  end

  it "summarises an order" do
    janus.execute(get_order) do |mock|
      order = OrdersClient.new(mock.url).order(42)
      expect(order.summary).to start_with("Order 42: ")
    end
  end
end
```

Run it with `bundle exec rspec`. With Minitest, require `pact_janus/minitest` instead, and call `use_janus` in the
test class ([Test frameworks](test-frameworks.md)). Names are written into the contract as you give them, so a
member the provider calls `shippedAt` is `shippedAt:` here too.

## What happens when it runs

1. **The interaction is sent to the engine**, which checks it and works out its variants. This one has
   three choices: `status` is `PENDING` or `SHIPPED`, `shippedAt` is present or absent, and `items` has
   one element or more than one. That is eight combinations, few enough that the engine runs them all.
2. **Your closure runs once per variant.** Each time, the mock serves that variant's response:
   `{"id":42,"status":"SHIPPED","items":[…]}` with no `shippedAt`, for example. The closure gets the
   mock's URL, and the variant, if you want to know which one is running.
3. **The engine checks what the mock received.** If your client sent a request the interaction does not
   describe (a different path, a missing header), that variant fails, even if the closure passed.
4. **Every variant must pass.** If any closure throws, or any request did not match, the test fails with
   each failing variant named, and the engine **withholds the contract**: nothing is written for a
   consumer whose code does not handle what it declared.
5. **After the last test, the contract is written** to `contracts/web-app-orders-api.janus.json`,
   relative to the working directory.

Suppose `summarise` read `order.shippedAt.slice(0, 10)` without checking. The variant where `shippedAt`
is absent would fail with a `TypeError`, and the failure would name it, `shippedAt=absent`. The test
caught exactly the case the `optional` declared. That is what variants are for:
[Variants](variants.md) explains how they are chosen and how to control them.

## What to describe

Describe what your code relies on, and nothing more:

- **Use plain values where only one value will do.** `status: 200`, `method: "GET"` and a fixed path are
  compared exactly.
- **Use a shape where any value of a kind will do.** `integer(42)` accepts any integer, `string("SKU-1")`
  any string. Your code is served the example.
- **Leave out what you do not read.** A provider may send members your shape does not name; they are
  ignored. Naming a member you never use only makes the provider's job harder.
- **Say `optional` only when it really may be missing**, and then make sure your code copes: it will be
  tested without it.

[Shapes](shapes.md) is the full list of helpers.

## Next

- [Shapes](shapes.md): every helper, and how headers, queries and bodies are compared.
- [Variants](variants.md): which variants run, excluding impossible combinations, and binding provider
  states to variants.
- [Messages](messages.md): when the provider sends a message instead of answering a request.
- [The contract file](contract-files.md): where it is written, how test files merge into it, and what to
  do with it.
- [Verifying with the CLI](../provider-tests/verifying-with-the-cli.md): the provider's side.
