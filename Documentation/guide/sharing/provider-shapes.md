# Provider shapes

Verification replays what consumers recorded, so it can only find problems in what consumers thought to
test. If the provider can send an order with status `CANCELLED` and no consumer's contract mentions it,
every verification passes, and the first consumer to meet a cancelled order finds out in production.

A **provider shape** closes that gap. It says what the provider may send, written in the same shape
language as a contract. [`janus check`](janus-check.md) compares the two.

There are two ways to get one: **record** it from the provider's own tests, or **derive** it from a
document that describes the API.

## Recording from the provider's tests

Your provider's own tests already call it in many states. A `ShapeRecorder` collects what those calls
answered, grouped by **operation**, the method and path template, as your router or OpenAPI document
writes it:

```ts
import { it } from "vitest";
import { pathTemplate } from "pact-janus";
import { useShapeRecorder } from "pact-janus/vitest";

const recorder = useShapeRecorder({ provider: "orders-api" });
const getOrder = { method: "GET", path: pathTemplate("/orders/{id}") };

it("returns a cancelled order", async () => {
  await seed({ id: "7", status: "CANCELLED" });
  const response = await fetch(`${baseUrl}/orders/7`);
  await recorder.observe(getOrder, response);
  // ... your test's own assertions
});
```

`useShapeRecorder` writes the shape after the file's last test: `shapes/orders-api.provider-shape.json`,
merged with what every other test file recorded. Each observation of an operation widens the shape: an
`anyOf` of every status value seen, a member that was sometimes missing is `optional`, a list that was
sometimes empty may be empty.

```java
ShapeRecorder recorder = ShapeRecorder.forProvider("orders-api").withSource("OrdersApiTest");
HttpResponse<byte[]> response = client.send(request, BodyHandlers.ofByteArray());
recorder.observe(Map.of("method", "GET", "path", pathTemplate("/orders/{id}")), ShapeRecorder.Response.of(response));
// ... after the last test
recorder.finish();
```

```rust
let recorder = ShapeRecorder::new("orders-api").source("tests/orders.rs");
recorder.observe(
  |r| r.method("GET").path(path_template_alone("/orders/{id}")),
  RecordedResponse::new(200).header("content-type", "application/json").body(body),
  Observation::new(),
)?;
// ... after the last test
recorder.finish()?;
```

```ruby
RSpec.describe "the orders API" do
  use_shape_recorder provider: "orders-api" # from pact_janus/rspec, or pact_janus/minitest

  it "returns a cancelled order" do
    get "/orders/7" # rack-test's, or a Rails request spec's
    path = PactJanus::Shapes.path_template("/orders/{id}")
    shape_recorder.observe({ method: "GET", path: path }, last_response)
  end
end
```

Messages are recorded with `observeMessage` (`observe_message` in Rust and Ruby), naming the message by what fixes
it, such as its queue: `{ metadata: { queue: "orders.placed" } }`.

A recorded shape claims **what the provider's tests produced**, not everything the provider can do. If no
test ever produces a cancelled order, the shape will not mention `CANCELLED`. That is a gap in the
provider's tests, and it is honest about it: each shape records where it came from.

## Deriving from an API description

A provider that publishes an OpenAPI or AsyncAPI document has a shape without recording one:

```sh
janus derive openapi.yaml --provider orders-api --write shapes/orders-api.provider-shape.json
```

| Document | Entries |
|---|---|
| OpenAPI 3.0 or 3.1, JSON or YAML | one per operation and documented response status |
| AsyncAPI 2.x or 3.0 | one per message the application sends, and per reply it answers a request with |
| a `.proto` file, with `--message <full name>` (repeatable) | one per message named, read with the protobuf component |

`janus derive` reports everything the mapping could not carry, each with a code: a `minItems` that is not
stated (so the list is written as possibly empty, unless you pass `--assume-non-empty`), a schema with no
type, a `default` response, and so on. `--quiet` hides them; `--output json` gives the shape and the
losses as one document. `--base-path` says what path the consumers' requests put before the document's
paths, when its `servers` do not.

A derived shape says what the document allows, which is often more than any test produced: any `id`
rather than the few a test used. Findings against it can be noisier, so `janus check` can treat each
source differently (see [Policy](janus-check.md#policy)).

## Where shapes go

Keep provider shapes where `janus check` can read them: committed beside the provider, produced as a CI
artifact, or (once brokers support them) published with
`janus publish shapes/ --provider-app-version "$GIT_COMMIT"` (see
[Using a Pact Broker](pact-broker.md#provider-shapes-and-the-broker)).
