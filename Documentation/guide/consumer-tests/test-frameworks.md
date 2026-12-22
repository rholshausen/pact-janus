# Test frameworks

A consumer suite shares one `Janus` object per test file (or class, or test binary). It starts one engine
session, and when the last test has run it is **finalised**: the session ends and the engine writes the
contract, or withholds it and fails the suite. Each integration below does the finalising for you.

| Framework | Set up with | Each variant as a test |
|---|---|---|
| Vitest | `useJanus(config)` from `pact-janus/vitest` | `await janus.variants(i, closure)` |
| Jest, ES modules | `useJanus(config)` from `pact-janus/jest` | `await janus.variants(i, closure)` |
| Jest, CommonJS | `useJanus(config)` from `pact-janus/jest` | no |
| JUnit 5 | `@RegisterExtension static final JanusExtension` | `@TestFactory` returning `janus.variants(i, closure)` |
| Spock 2 | `@Shared @AutoCleanup("finalise") Janus` | `where: variant << janus.variants(i)` |
| Rust, `cargo test` | a `static` `Janus` with `finalise_at_exit()` | no |
| Rust, `#[tokio::test]` | the same, with `execute_async` | no |
| RSpec | `use_janus(...)` from `pact_janus/rspec` | `each_variant(i) { … }` |
| Minitest | `use_janus(...)` from `pact_janus/minitest` | `each_variant(i) { … }` |

## TypeScript

### Vitest

```ts
import { useJanus } from "pact-janus/vitest";

const janus = useJanus({ consumer: "web-app", provider: "orders-api" });
```

`useJanus` registers an `afterAll` that finalises the session. A withheld contract is reported as the
file's error. `pact-janus/vitest` is an ES module only, as Vitest is: import it, even from a CommonJS
project.

### Jest

```ts
import { useJanus } from "pact-janus/jest";

const janus = useJanus({ consumer: "web-app", provider: "orders-api" });
```

It works from CommonJS and from ES modules, and needs nothing installed beside Jest (it uses
`@jest/globals`, so `injectGlobals: false` is fine). A withheld contract is reported as "Test suite
failed to run". `janus.variants(...)` needs a top-level `await`, which Jest only allows in an ES module
test file, run under Node's `--experimental-vm-modules`.

### Anything else

Create the object yourself and finalise it in your framework's after-all hook:

```ts
import { Janus } from "pact-janus";

const janus = new Janus({ consumer: "web-app", provider: "orders-api" });
after(async () => {
  await janus.finalise();      // throws ContractWithheldError if any variant failed
});
```

`janus.variantTests(interaction, closure)` returns each variant as `{ name, run }`, for a framework that
can register tests after an `await`.

### Do not run tests concurrently

The mock serves one variant at a time, so two `execute` calls in flight on one `Janus` would serve each
other's responses. Tests in one file run one after another by default; do not use `test.concurrent` with
a shared `Janus`. Separate test files are fine: Vitest and Jest run them in separate workers, each with
its own engine, and their contracts are merged ([The contract file](contract-files.md)).

### Options

| Option | Default | What it does |
|---|---|---|
| `consumer`, `provider` | required | the names the contract is written for |
| `contractDir` | `contracts` | where the contract is written, relative to the working directory |
| `overwriteContract` | `false` | replace the file rather than merge into it |
| `logLevel` | `LOG_LEVEL`, else `warn` | how much the engine logs |
| `components` | none | components to load, for content types the engine has no built-in for |
| `redaction` | | extra request or response members to record as `"[redacted]"`, or credentials to keep |
| `engine` | the pinned release | `{ command }`, a `janus-engine` to run; `JANUS_ENGINE` does the same |

## Java

### JUnit 5

```java
@RegisterExtension
static final JanusExtension janus = JanusExtension.of("web-app", "orders-api");
```

The extension must be in a `static` field. It finalises the session after the class's last test, and a
withheld contract fails the class with a `ContractWithheldException` naming each interaction and variant
that did not verify.

Options are a `JanusOptions`:

```java
static final JanusExtension janus = JanusExtension.of("web-app", "orders-api",
    JanusOptions.defaults().withContractDirectory(Path.of("build/contracts")));
```

| Method | What it does |
|---|---|
| `withContractDirectory(Path)` | where the contract is written; default `contracts` under the working directory |
| `withContractOverwrite(boolean)` | replace the file rather than merge into it |
| `withComponents(List)` | components to load |
| `withRedacted(List)`, `withKept(List)` | extra members to redact, or credentials to keep |

JUnit 4 is not supported. Run JUnit 5 tests beside JUnit 4 ones on the JUnit Platform's vintage engine.

### Spock 2

Spock needs no extension:

```groovy
class OrdersClientSpec extends Specification {
  @Shared @AutoCleanup("finalise")
  Janus janus = Janus.of("web-app", "orders-api")

  @Shared
  Interaction getOrder = janus.interaction("get an order")
      .given("an order exists", [id: "42"])
      .request { it.method("GET").path("/orders/42") }
      .response { it.status(200).body(map("id", integer(42), "shippedAt", optional(string("2026-07-30")))) }

  def "reads an order"() {
    expect:
    janus.run(variant) { mock, v -> assert new OrdersClient(mock.url()).order(42).id() == 42 }

    where:
    variant << janus.variants(getOrder)
  }
}
```

It uses `import static io.pact.janus.sdk.Shapes.*`. Each row of the `where:` block is one variant,
named by its label, and `janus.execute(getOrder) { mock, variant -> ... }` runs them all in one feature
instead.

## Rust

```rust
use std::sync::LazyLock;
use pact_janus::Janus;

static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());
```

The tests in one test binary (one file under `tests/`, or a crate's unit tests) share the `static`.
`finalise_at_exit` finalises it when the test process exits, after the last test, and makes the run fail
with exit code 101 if the contract was withheld. Each failing variant also fails the test that ran it.

Under `#[tokio::test]`, use `execute_async` with an async closure:

```rust
#[tokio::test]
async fn reads_an_order() -> Result<(), pact_janus::Error> {
  JANUS
    .execute_async(&get_order(), async |mock, _variant| -> Result<(), reqwest::Error> {
      let order: serde_json::Value = reqwest::get(format!("{}/orders/42", mock.url())).await?.json().await?;
      assert_eq!(order["id"], 42);
      Ok(())
    })
    .await
}
```

Options are a `Config`:

```rust
use pact_janus::{Config, Janus};

Janus::with_config("web-app", "orders-api", Config::default().contract_dir("target/contracts")).finalise_at_exit()
```

`Config` also has `overwrite_contract`, `components` and `redaction`. Without `finalise_at_exit`, call
`JANUS.finalise()` yourself.

## Ruby

### RSpec

```ruby
require "pact_janus/rspec"

RSpec.describe OrdersClient do
  include PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"
end
```

`use_janus` makes the group's one `Janus`, called `janus` in its examples, in the group itself and in the groups
nested in it. It is finalised after the group's last example. A withheld contract is reported as an error outside
of examples, and fails the run.

`aggregate_failures` works as you would expect: a block's failed expectations are all reported, and fail its
variant. An example that calls `skip` inside a block is skipped, but its variant was not verified, so the contract
is withheld.

### Minitest

```ruby
require "minitest/autorun"
require "pact_janus/minitest"

class OrdersClientTest < Minitest::Test
  include PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"

  def test_reads_an_order
    get_order = janus.interaction("get an order")
                     .request(method: "GET", path: "/orders/42")
                     .response(status: 200, body: { id: integer(42), shippedAt: optional(string("2026-07-30")) })
    janus.execute(get_order) { |mock| assert_equal 42, OrdersClient.new(mock.url).order(42).id }
  end
end
```

Minitest does not say when a class's last test has run, so the contract is written after the whole run. A
withheld one is reported after Minitest's summary, and the run exits 1.

It works in `Minitest::Spec`'s `describe` blocks, and with `parallelize_me!`. Under Rails' `parallelize`, each
worker records its part and the parts are merged. A class that uses `each_variant` starts the engine as its file
loads, which a forked worker cannot share, so run those with `parallelize(workers: 1)`.

### Anything else

Create the object yourself, and finalise it in your framework's after-all hook:

```ruby
require "pact_janus"

janus = PactJanus::Janus.new(consumer: "web-app", provider: "orders-api")
# ... after the last test
janus.finalise # raises PactJanus::ContractWithheldError if any variant failed
```

`janus.variants(interaction)` returns each variant with a `name` and a `run { |mock| … }`.

### Options

`use_janus` and `Janus.new` take the same ones:

| Option | Default | What it does |
|---|---|---|
| `consumer:`, `provider:` | required | the names the contract is written for |
| `contract_dir:` | `contracts` | where the contract is written, relative to the working directory |
| `overwrite_contract:` | `false` | replace the file rather than merge into it |
| `logger:` | none | a `Logger` for the engine's log; without one, warnings go to standard error |
| `components:` | none | components to load |
| `redaction:` | | extra members to redact, or credentials to keep: `{ add: [...], keep: [...] }` |
| `engine:` | the pinned release | the path of a `janus-engine` to run; `JANUS_ENGINE` does the same |
