# Messages

Not every provider answers requests. When a service publishes an event to a queue or topic, the
consumer is the code that handles the message, and the contract describes the message it needs.

A message has **metadata** (the queue, a content type, headers) and a **body**, each described with
shapes as an HTTP response is. There is no mock server: your test is handed each variant's message,
and passes it to the handler under test.

## An asynchronous message

### TypeScript

```ts
import { expect, it } from "vitest";
import { useJanus } from "pact-janus/vitest";
import { integer, optional, string, whenVariant } from "pact-janus";
import { handleOrderPlaced } from "../src/handlers.js";

const janus = useJanus({ consumer: "shipping", provider: "orders" });

const orderPlaced = janus
  .message("an order was placed")
  .given("an order exists", { noted: whenVariant("note", "present") })
  .contents({
    metadata: { queue: "orders.placed" },
    body: { id: integer(42), note: optional(string("fragile")) },
  });

it("handles an order-placed event", async () => {
  await janus.execute(orderPlaced, (message, variant) => {
    const label = handleOrderPlaced(message.json());
    expect(label).toMatch(/^order 42/);
  });
});
```

The closure is handed a `ReceivedMessage`: `body` (the octets), `contentType`, `metadata`, and `text()`
and `json()` to read the body.

### Java

```java
final MessageInteraction orderPlaced = janus.message("an order was placed")
    .given("an order exists", map("noted", whenVariant("note", "present")))
    .contents(m -> m
        .metadata("queue", "orders.placed")
        .body(map("id", integer(42), "note", optional(string("fragile")))));

@Test
void handlesAnOrderPlacedEvent() {
  janus.execute(orderPlaced, (message, variant) -> {
    OrderPlaced event = message.json(OrderPlaced.class);
    assertTrue(new ShippingHandler().handle(event).startsWith("order 42"));
  });
}
```

`ReceivedMessage` has `body()`, `contentType()` (an `Optional`), `metadata()`, `text()`, `json()` and
`json(Class<T>)`.

### Rust

```rust
let order_placed = JANUS
  .message("an order was placed")
  .given_with("an order exists", [("noted", when_variant("note", "present"))])
  .contents(|m| {
    m.metadata("queue", "orders.placed")
      .body(template!({ "id": integer(42), "note": optional(string("fragile")) }))
  });

JANUS.execute(&order_placed, |message, _variant| -> Result<(), Box<dyn std::error::Error>> {
  let label = handle_order_placed(&message.json()?)?;
  assert!(label.starts_with("order 42"));
  Ok(())
})
```

### Ruby

```ruby
RSpec.describe ShippingHandler do
  include PactJanus::Shapes

  use_janus consumer: "shipping", provider: "orders"

  it "handles an order-placed event" do
    order_placed = janus.message("an order was placed")
                        .given("an order exists", noted: PactJanus.when_variant("note", "present"))
                        .contents(metadata: { queue: "orders.placed" },
                                  body: { id: integer(42), note: optional(string("fragile")) })
    janus.execute(order_placed) do |message|
      expect(ShippingHandler.new.handle(message.json)).to start_with("order 42")
    end
  end
end
```

`ReceivedMessage` has `body` (the octets, a binary String), `content_type`, `metadata`, `text`, `json` and
`request`.

## A synchronous message

Some messaging is request and reply: the consumer sends a message and the provider answers with one.
Describe the request with `.request(...)` and the reply with `.contents(...)`. The closure is handed the
reply, and the request through it:

```ts
const area = janus
  .message("a square's area")
  .request({ body: { side: 3 } })
  .contents({ body: { area: integer(9) } });

await janus.execute(area, (reply) => {
  expect(reply.request?.json()).toEqual({ side: 3 });
  expect(reply.json()).toEqual({ area: 9 });
});
```

## Bodies

A message body is JSON unless you say otherwise. For another type, use `content(mediaType, document)`,
as for an HTTP body ([Shapes](shapes.md#bodies-that-are-not-json)):

```ts
const cancelled = janus.message("an order was cancelled").contents({ body: content("text/plain", "cancelled") });
```

Variants work exactly as for HTTP: the message above is handed to your closure with `note` and without
it, and the provider state says which one the provider must produce. See [Variants](variants.md).

## The provider's side

The provider proves it sends these messages by producing each one on request during verification: from a
message producer in its own test, or from an HTTP endpoint that answers as today's Pact message
verification does. See [Verifying messages](../provider-tests/verifying-messages.md).
