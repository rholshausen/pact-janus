# Verifying messages

A message interaction is verified by asking the provider to **produce** the message (after setting up its
provider states, as for any interaction) and checking it against the contract's shapes: its metadata and
its body. Nothing is sent to a queue. What is verified is the code that builds the message.

## In a test: a message producer

Add a producer for each message description. It receives the request for the message and returns the
message the provider would send:

```ts
const result = await new Verifier({ providerUrl: url, pacts: ["contracts/shipping-orders.janus.json"] })
  .state("an order exists", ({ noted }) => { fixtures.order = noted ? withNote() : withoutNote(); })
  .message("an order was placed", () => ({
    body: orderPlacedEvent(fixtures.order),          // a value is written as JSON
    contentType: "application/json",
    metadata: { queue: "orders.placed" },
  }))
  .verify();
```

```java
// JanusProviderExtension: an annotated method
@ProvidesMessage("an order was placed")
Message orderPlaced(Map<String, Object> request) {
  return Message.of(events.orderPlaced(fixtures.order()))
      .withContentType("application/json")
      .withMetadata(Map.of("queue", "orders.placed"));
}

// or on a Verifier
Verifier.forProvider(url).withPacts(pacts)
    .message("an order was placed", request -> Message.of(events.orderPlaced(fixtures.order())))
    .verify();
```

```rust
Verifier::new(url, Source::pacts(["contracts/shipping-orders.janus.json"]))
  .message("an order was placed", |_request: Map<String, Value>| {
    ProducedMessage::json(order_placed_event())
      .content_type("application/json")
      .metadata("queue", "orders.placed")
  })
  .verify()?;
```

```ruby
verifier = PactJanus::Verifier.new(provider_url: url, pacts: "contracts/shipping-orders.janus.json")
verifier.message("an order was placed") do
  PactJanus::ProducedMessage.new(body: order_placed_event, content_type: "application/json",
                                 metadata: { queue: "orders.placed" })
end
verifier.verify
```

The body may be bytes, a string, or any other value, which is written as JSON. Without a content type the
body is unlabelled, and its type is read from the metadata's `contentType`, or else from the bytes
themselves. The request the producer receives is Pact's: `description`, `providerStates`, and for a
synchronous message, the `request` it answers.

A message description that no producer handles fails, as `message-not-produced`.

A provider URL is still required, even when every interaction is a message.

## With the CLI: an HTTP endpoint

`janus verify` asks for each message over HTTP, as today's Pact verifiers do: it POSTs the description and
provider states to the provider URL, and reads the response as the message. Its body is the message body,
its `Content-Type` labels it, and a `Pact-Message-Metadata` header (base64-encoded JSON) carries the
metadata.

Send the `Content-Type`. A v4 pact's message that is answered without one fails, as it does with today's
verifier, even when its body is plainly JSON.

If your provider already has such an endpoint for pact-js or pact-jvm, it works unchanged. To send message
requests somewhere other than the provider URL:

```sh
janus verify contracts/ --provider-url http://localhost:8080 --transports message:8081/messages
```

`--transports` takes `name:port[/path]`: `http` for HTTP interactions, and `message` (or `async-message`,
`sync-message`, or a transport a pact names) for messages.

## With a hook

Anything else is a `produce-message` hook in [`verifier.janus.yaml`](hooks.md): an `http` hook with
`format: pact-message` to name an endpoint, or a `script` or `exec` hook that builds the message itself. A
configuration that declares its own `produce-message` hook replaces the CLI's default endpoint.

## Synchronous messages

A synchronous message is a request and a reply. The producer is handed the consumer's request (`request`
in what it receives) and returns the reply.
