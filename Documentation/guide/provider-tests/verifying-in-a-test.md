# Verifying in a test

If your provider is written in TypeScript, Java, Rust or Ruby, you can verify it from its own test suite. The
test starts the provider (or a test instance of it), sets provider states up with ordinary functions, and
fails when verification fails. It runs the same engine and the same checks as `janus verify`.

Every SDK's `Verifier` works the same way:

1. Create it with the provider's URL and **one source** of contracts: files, a Pact Broker, or URLs.
2. Add **state handlers**, **request filters** and **message producers**: functions in your test.
3. Call `verify`. It runs every interaction and variant once, prints the run's report, and fails if
   anything failed.

Nothing happens until `verify`. Behind the scenes each function you add becomes a hook the engine calls
over a local, token-protected connection, so it can do anything your test can: use your repositories,
your fixtures, your mocks of downstream services.

## TypeScript

```ts
import { afterAll, beforeAll, expect, it } from "vitest";
import { StateUnsupportedError, Verifier } from "pact-janus";
import { createApp } from "../src/app.js";
import { orders } from "../src/store.js";

let server: import("node:http").Server;
let url: string;

beforeAll(async () => {
  server = createApp().listen(0);
  await new Promise((resolve) => server.once("listening", resolve));
  url = `http://127.0.0.1:${(server.address() as import("node:net").AddressInfo).port}`;
});
afterAll(() => server.close());

it("satisfies its consumers", async () => {
  const result = await new Verifier({ providerUrl: url, pacts: ["contracts/web-app-orders-api.janus.json"] })
    .state("an order exists", ({ id, status, shipped }) => {
      if (status === "SHIPPED" && shipped === false) {
        throw new StateUnsupportedError("a shipped order always has a shipping date");
      }
      orders.put({ id: String(id), status: String(status ?? "PENDING"), shipped: shipped !== false });
      return { id };
    })
    .state("no orders exist", { setup: () => orders.clear(), teardown: () => orders.reset() })
    .requestFilter((request) => ({
      ...request,
      headers: { ...(request.headers as object), authorization: ["Bearer test-token"] },
    }))
    .verify();

  expect(result.status).toBe("verified");
}, 60_000);
```

- `state(name, setup)` or `state(name, { setup, teardown })`. `setup` receives the state's parameters and
  may return an object of values for the request (see [Provider states](provider-states.md)). Throw
  `StateUnsupportedError` when the provider cannot reach the state.
- `requestFilter(filter, { changes })` receives the request (`method`, `path`, `query`, `headers`, `body`;
  each header a list of values) and returns it changed. By default it may change only `headers`; list other
  parts in `changes`.
- `message(description, produce)`: see [Verifying messages](verifying-messages.md).
- `verify()` resolves with the result when the run verified, or was filtered, and rejects with a
  `VerificationFailedError` naming each failure otherwise.

| Option | What it is |
|---|---|
| `providerUrl` | required: the provider's base URL |
| `pacts` | paths of contracts or v1–v4 pact files |
| `broker` | fetch from a Pact Broker instead ([Using a Pact Broker](../sharing/pact-broker.md)) |
| `urls` | fetch pacts by URL instead |
| `options` | the run's options: `filter`, `variants`, `publish`, `"stop-on-first-failure"`, `"unhandled-states"` |
| `transport` | provider connection options: `headers` for every request, `client` for TLS, proxy and timeouts |
| `config` | a [`verifier.janus.yaml`](hooks.md), whose hooks run before your functions |
| `components` | [components](../more/components-and-plugins.md) to load |
| `logLevel` | how much the engine logs |

`pact-janus` imports no test framework, so this works under Vitest, Jest, or anything else.

## Java

### With JUnit 5, one test per interaction

`JanusProviderExtension` reports each interaction (and each variant) as a test of its own, and finds state
handlers and message producers as annotated methods, as pact-jvm's provider tests do:

```java
import io.pact.janus.sdk.JanusProviderExtension;
import io.pact.janus.sdk.State;
import io.pact.janus.sdk.StateUnsupportedException;
import io.pact.janus.sdk.Verifier;

class OrdersProviderTest {
  static final OrdersApp app = OrdersApp.start(0);

  @RegisterExtension
  static final JanusProviderExtension janus = JanusProviderExtension.of(() -> Verifier
      .forProvider("http://localhost:" + app.port())
      .withPacts(List.of(Path.of("contracts/web-app-orders-api.janus.json"))));

  @State("an order exists")
  Map<String, Object> anOrderExists(Map<String, Object> params) {
    if ("SHIPPED".equals(params.get("status")) && Boolean.FALSE.equals(params.get("shipped"))) {
      throw new StateUnsupportedException("a shipped order always has a shipping date");
    }
    app.orders().put(params);
    return Map.of("id", params.get("id"));
  }

  @State(value = "an order exists", action = State.Action.TEARDOWN)
  void removeTheOrder(Map<String, Object> params) {
    app.orders().clear();
  }

  @TestFactory
  Stream<DynamicTest> pacts() {
    return janus.interactions(this);
  }

  @AfterAll
  static void stop() {
    app.stop();
  }
}
```

A failed interaction fails its test with its mismatches. A failure in a pending pact (see
[Using a Pact Broker](../sharing/pact-broker.md)) is reported as aborted, not failed. A `@State` method
takes no parameter or the state's parameters as a `Map`, and may return a `Map` of values. A
`@ProvidesMessage("description")` method produces a message.

### Without the extension

```java
VerificationResult result = Verifier.forProvider("http://localhost:" + port)
    .withPacts(List.of(Path.of("contracts/web-app-orders-api.janus.json")))
    .state("an order exists", params -> {
      orders.put(params);
      return Map.of("id", params.get("id"));
    })
    .requestFilter(request -> {
      Map<String, Object> headers = new LinkedHashMap<>((Map<String, Object>) request.get("headers"));
      headers.put("authorization", List.of("Bearer test-token"));
      Map<String, Object> changed = new LinkedHashMap<>(request);
      changed.put("headers", headers);
      return changed;
    })
    .verify();
```

`verify()` returns the result when the run verified or was filtered, and throws a
`VerificationFailedException` naming each failure otherwise. The other options are `withBroker`,
`withUrls`, `withOptions`, `withTransport`, `withConfig` and `withComponents`, as in the TypeScript table.

## Rust

```rust
use pact_janus::{Source, StateUnsupported, Verifier};
use serde_json::{Map, Value, json};

#[test]
fn satisfies_its_consumers() -> Result<(), pact_janus::Error> {
  let provider = start_provider();   // your own test server, on a free port

  let result = Verifier::new(provider.url(), Source::pacts(["contracts/web-app-orders-api.janus.json"]))
    .state("an order exists", |params: Map<String, Value>| {
      let shipped = params.get("shipped").and_then(Value::as_bool).unwrap_or(true);
      if params.get("status").and_then(Value::as_str) == Some("SHIPPED") && !shipped {
        return Err(StateUnsupported::new("a shipped order always has a shipping date"));
      }
      provider.orders().put(&params);
      Ok(json!({ "id": params.get("id") }))
    })
    .request_filter(|mut request: Map<String, Value>| {
      if let Some(Value::Object(headers)) = request.get_mut("headers") {
        headers.insert("authorization".into(), json!(["Bearer test-token"]));
      }
      request
    })
    .verify()?;

  assert_eq!(result.status, "verified");
  Ok(())
}
```

- `state`, and `state_with_teardown`, take a closure from the parameters to anything that converts to a
  result: `()`, a JSON object of values, an `Option` or a `Result`. An `Err(StateUnsupported)` says the state
  cannot be reached; any other `Err` fails the setup.
- `request_filter` returns the request, and may change its headers; `request_filter_changing(["headers",
  "body"], filter)` names the parts it may change.
- `verify()` returns `Err(Error::VerificationFailed)` naming each failure.
- `verify_async()` (and `state_async`, `message_async`) leave a Tokio test's runtime free to serve the
  provider on it, under `#[tokio::test]`.
- `Source::broker(json!({ ... }))` and `Source::urls(json!({ ... }))` fetch contracts instead; `options`,
  `transport`, `config` and `components` are as in the TypeScript table.

## Ruby

```ruby
require "pact_janus"

RSpec.describe "the orders API" do
  # A server for the examples: Puma, WEBrick, or your framework's own test server, on a free port.
  before(:context) { @provider = start_provider }
  after(:context) { @provider.stop }

  it "satisfies its consumers" do
    verifier = PactJanus::Verifier.new(provider_url: @provider.url,
                                       pacts: "contracts/web-app-orders-api.janus.json")

    verifier.state("an order exists", teardown: ->(_params) { Order.delete_all }) do |params|
      if params["status"] == "SHIPPED" && params["shipped"] == false
        raise PactJanus::StateUnsupportedError, "a shipped order always has a shipping date"
      end

      Order.create!(id: params["id"], status: params["status"] || "PENDING", shipped: params["shipped"] != false)
      { id: params["id"] }
    end

    verifier.request_filter do |request|
      request.merge("headers" => { **request["headers"].to_h, "authorization" => ["Bearer test-token"] })
    end

    expect(verifier.verify.status).to eq("verified")
  end
end
```

- `state(name, teardown:) { |params| … }`. The parameters' keys are Strings. A Hash the block returns is values
  for the request, and anything else, such as a record it created, is ignored. Raise
  `PactJanus::StateUnsupportedError` when the provider cannot reach the state.
- `request_filter(changes: ["headers"]) { |request| … }` returns the request, changed, or `nil` to leave it as it
  is. `changes:` names the parts it may change.
- `verify` returns the result when the run verified, or was filtered, and raises a
  `PactJanus::VerificationFailedError` naming each failure otherwise.
- Handlers run on the test's own thread, so they see its database transaction, its stubs and its
  thread-locals. End one early with `next`, not `return`.
- `broker:` and `urls:` fetch contracts instead of `pacts:`. `options:`, `transport:`, `config:` and `components:` are
  as in the TypeScript table, and `logger:` is a `Logger`.

It needs no RSpec: a `Verifier` works in any test.

## What the report looks like

Every SDK prints the engine's report as the run goes, the same text `janus verify` prints: each
interaction and variant, its provider states and outcome, each mismatch, and a summary. Logging is set as
described in [Installation](../getting-started/installation.md#logging).

## Moving from pact-js, pact-jvm or pact_verifier

Three SDKs also have the provider API you use today, on the engine: `pact-janus/verifier` for pact-js,
`janus-facade` for pact-jvm, and `pact_janus_verifier` for Rust. See
[Moving from Pact](../more/moving-from-pact.md).
