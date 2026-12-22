# Ruby SDK style guide

Filled in from the skeleton at
[`Documentation/specs/sdk-specification/examples/style-guide-skeleton.md`](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md),
per SDK spec §5. This file records how the
[behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json) is
*expressed* in Ruby; it never changes what a primitive means. Where the two disagree, the behavioural
specification wins. The SDK's design is
[ADR 0139](../../Documentation/decisions/0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md).

```ruby
RSpec.describe OrderClient do
  include PactJanus::Shapes

  it "gets an order" do
    get_order = janus.interaction("get an order")
                     .given("an order exists", id: 42)
                     .request(method: "GET", path: "/orders/42")
                     .response(status: 200, body: { id: integer(42), note: optional(string("urgent")) })
    janus.execute(get_order) do |mock|
      expect(OrderClient.new(mock.url).get(42).id).to eq(42)
    end
  end
end
```

## Naming and module layout

- **Case.** Primitive ids become snake_case methods: `each-like` is `each_like`, `path-template` is
  `path_template`. No helper's name is reserved in Ruby.
- **Options are keywords, and maps are Hashes.** `each_like(items, min: 0)`, `datetime("…", format: "…")`. A
  method whose last argument is a map of the user's own names takes a Hash, so it is written with or
  without braces: `given("an order exists", id: 42)`, `optional(id: 1)`,
  `generated(1, "pact:RandomInt", min: 1, max: 10)`. `each_like` and `variant_cases` take keywords too, so
  their Hash needs its braces: `each_like({ id: integer(42) })`.
- **Where each primitive lives.**

  | Primitive(s) | Ruby |
  |---|---|
  | `janus` | `PactJanus::Janus.new(consumer:, provider:)`, and `contract_dir:`, `overwrite_contract:`, `components:`, `redaction:`, `logger:`, `engine:` |
  | `interaction` | `janus.interaction(description)` |
  | `given` | `.given(name, params)` |
  | `request`, `response` | `.request(method:, path:, query:, headers:, body:)`, `.response(status:, headers:, body:)` |
  | `when-variant`, `variant-cases` | `PactJanus.when_variant(dimension, point)`, `PactJanus.variant_cases(dimension, { point => value }, default:)` |
  | `exclude` | `.exclude({ status: "SHIPPED", shippedAt: "absent" }, reason)`: a Hash keeps the order written. An Array of pairs is taken too |
  | `message` | `janus.message(description)` |
  | `message-contents`, `message-request` | `.contents(metadata:, body:)`, `.request(metadata:, body:)` |
  | `execute` | `janus.execute(interaction) { \|mock, variant\| … }`; for a message, the block is handed a `ReceivedMessage` |
  | `finalise` | `janus.finalise` |
  | `verifier` | `PactJanus::Verifier.new(provider_url:, pacts: \| broker: \| urls:)`, and `options:`, `transport:`, `config:`, `components:`, `plugin_bridge:`, `logger:`, `engine:` |
  | `state-handler`, `request-filter`, `message-producer` | `verifier.state(name, teardown: callable) { \|params\| … }`, `.request_filter(changes: ["headers"]) { \|request\| … }`, `.message(description) { \|request\| … }` |
  | `verify` | `verifier.verify` |
  | `shape-recorder` | `PactJanus::ShapeRecorder.new(provider:, source: __FILE__)`, and `shape_dir:`, `evidence_dir:`, `policy:`, `logger:`, `engine:` |
  | `observe`, `observe-message` | `recorder.observe(operation, response, description:, states:, request:)`, `.observe_message(operation, message, description:, states:, request:)` |
  | `finish-recording` | `recorder.finish` |
  | `literal` | no call site: any plain value where a shape goes |
  | `json`, `content`, `header-list`, `path-template`, `integer`, `number`, `decimal`, `string`, `boolean`, `datetime`, `date`, `time`, `regex`, `any-of`, `one-of`, `optional`, `nullable`, `forbidden`, `generated`, `each-like` | module functions of `PactJanus::Shapes`: call them on it, or `include` it, which makes them private methods of the test |

- **Files.** `lib/pact_janus/generated/` is the bindings, written by `tools/bindings` and never edited, over
  the hand-written `document.rb`. `lib/pact_janus/engine.rb` and `engine/` are the embedding, with the pin
  `tools/engine-pin` writes. `loopback.rb` serves a verification's handlers. The rest is the idiomatic layer.
- **The bindings stay inside**, but for the results an error or `finalise` carries (`InteractionResult`,
  `VariantResult`, `RefusedInteraction`, `ErrorLayer`), which are the engine's as it sent them.
  `Variant#descriptor` is the engine's Hash.

## The async model

- **Blocking.** Every call blocks its thread until the engine answers.
- **While a block runs**, a thread reads the mock's exchanges every 100 ms and logs them (ADR 0084), and
  once more when the block ends.
- **Several threads may share one `Janus`**, as Minitest's `parallelize_me!` has them do: one engine, one
  session and one mock between them. Exchanges with the engine go one at a time.
- **A provider's handlers run on the test's thread**, one at a time, while the run is driven on another
  (ADR 0126 decision 2). So a handler uses the test's database connection, its transaction, its stubs and its
  thread-locals, and a provider served on a thread of the same process keeps answering.
- **What a consumer test's block may do.**
  - It fails its variant by raising anything. RSpec's and Minitest's assertions are `Exception`s and not
    `StandardError`s, so `execute` rescues `Exception`, reports it, and runs the other variants.
  - The process ending (`SystemExit`, a signal), running out of memory, and a `Timeout` *around* `execute`
    are not a variant's failure. They pass through, and the variant is not reported. A `Timeout` inside the
    block is.
  - `break`, or a `return` from the test, leaves `execute` with that variant unreported and the rest not
    run, so the engine withholds the contract. `next` ends one variant's run, which passes.

## The error surface

- `PactJanus::Error`, a `StandardError`, is every one of these:
  - `EngineError`: an error the engine answered with, with its `code`, `category`, `details`, `problems` and
    `chain`. One class whatever the code, since the vocabulary is open: match on `code`.
  - `VariantsFailedError`: `execute` ran every variant and the engine did not verify at least one. Its
    `failures` have the `variant`, the engine's `result` and the `cause`. Its own `cause` is the first
    failure's, so a test framework prints the assertion and its backtrace too.
  - `ContractWithheldError`: `finalise` wrote no contract. It names each `interactions`.
  - `VerificationFailedError`: the provider failed its verification. It has the `result`, and the `failures`
    among its results.
  - `StateUnsupportedError`: raised by a state handler, not by the SDK (below).
  - `EngineNotStartedError`: no engine could be started or fetched, saying how to get one.
  - `EmbeddingError`: the engine stopped answering, or is too old for this SDK.
- **A mistake in the call is Ruby's own error, raised at the call**: `ArgumentError` for a wrong combination
  (`any_of` with nothing, one name given twice, a second generator, a Regexp's flags), and `TypeError` for a
  value that is of the wrong kind there (a `content` in a document, a `header_list` in a query, a value JSON
  does not have). Whether a shape is valid is the engine's to say, through `interaction-invalid`.

## Builder ergonomics

- **A chain**, each call answering the builder it changes. Calling `request` or `response` again replaces
  that part. What is not given is not declared, and `body: nil` declares a null.
- **Names are Symbols or Strings**, and are written as given: `{ content_type: … }` is the member
  `content_type`, in headers as elsewhere. One name given both ways is refused.
- **Values are JSON's**: a Hash, an Array, a String, an Integer, a finite Float, `true`, `false` and `nil`. A
  Symbol, a Date, a Time or a BigDecimal is refused, because what it should be written as is the test's to
  say. `100.0` stays `100.0`, a decimal.
- **`regex` takes a String or a Regexp**, whose source is the pattern. A flag (`i`, `m`, `x`, `n`) is refused,
  since the pattern would lose it; write `(?i)`. In the engine's patterns, `^` and `$` are the ends of the
  value, where in Ruby they are the ends of a line. `\A` and `\z` mean the same in both.
- **A multipart body** is `content` with the multipart component's document (ADR 0040), and a message's
  `body` is its octets, which a parser reads as it reads the producer's:

  ```ruby
  bundle = janus.message("a test case bundle").contents(
    metadata: { contentType: "multipart/form-data; boundary=BUNDLE" },
    body: content("multipart/form-data; boundary=BUNDLE", {
      testcase: [{ headers: { "content-type" => "text/plain" }, filename: "cases.yaml", body: regex(/marker:\s*v1/, "marker: v1") }]
    })
  )
  janus.execute(bundle) { |message| BundleParser.new(StringIO.new(message.body), message.content_type).read }
  ```

## Provider verification

```ruby
verifier = PactJanus::Verifier.new(provider_url: "http://127.0.0.1:9292", pacts: "contracts/web-app-orders-api.janus.json")
verifier.state("an order exists", teardown: ->(_) { Order.delete_all }) { |params| Order.create!(id: params["id"]) }
verifier.request_filter do |request|
  request.merge("headers" => { **request["headers"].to_h, "authorization" => ["Bearer #{token}"] })
end
verifier.message("an order placed event") do
  PactJanus::ProducedMessage.new(body: OrderPlaced.new(order).to_json, content_type: "application/json")
end
verifier.verify
```

- **The documents the engine reads** (`broker`, `urls`, `options`, `transport`, `components`) are keyed as the
  protocol spells them, by Symbols or Strings (`"consumer-version-selectors":`), and passed as given. What a
  handler is given is read from JSON, so its keys are Strings.
- **A handler's block returns whatever its last line does**, so what it means depends on the handler:
  - A state's: a Hash is the state's values, and anything else, a record it created say, is none. It raises
    `PactJanus::StateUnsupportedError` with a reason to say this provider cannot be in the state.
  - A request filter's: the request, or `nil` to change nothing. It is given only the slots the request has, so
    one with no headers has no `"headers"`. A block that ends with
    `request["headers"]["authorization"] = [...]` returns that Array, so anything that is not the request
    fails the handler and says why, rather than send the request unchanged.
  - A message's: a `PactJanus::ProducedMessage`, and nothing else. A `body` that is a binary String is its
    octets, any other String is sent as UTF-8, and a Hash or an Array as its JSON, of JSON's values only.
    Best is what the provider's own code writes.
- **What a handler raises is its failure**, an assertion included, with the exceptions a consumer test's block
  has. A handler ends early with `next`. A `return` in one would end the test, which would pass with nothing
  verified, so it raises a `LocalJumpError`. Under the `Timeout` that Ruby 3.2 comes with, a timeout inside a
  handler cannot be told from a `return`, and raises that too.
- **`verify` answers a `VerificationResult`** (`status`, `summary`, `results`, `warnings`, the last three the
  engine's Hashes) for `verified` and `filtered` runs. A test that must not pass a filtered run checks `status`.
- **The run's report**, which the engine lays out, is written to `$stdout` as it arrives (ADR 0059).
- **A run cut short** by a `Timeout` or an interrupt ends its engine, which is killed if it is still waiting on
  the provider two seconds later.

## Recording a provider shape

```ruby
use_shape_recorder provider: "orders-api" # in the group or test class

shape_recorder.observe({ method: "GET", path: path_template("/orders/{id}") }, last_response) # in a test
```

- `observe` reads a `Net::HTTPResponse`, or anything with a `status`, `headers` and a String `body`: Rack's
  `MockResponse` (rack-test's `last_response`), Rails' `response`, Faraday's. For any other there is
  `PactJanus::RecordedResponse.new(status:, headers:, body:)`. None is asked for its request, so `request:`
  names it.
- A header is a String or an Array of field lines. A String is split at its line breaks, which is how Rack 2
  joins field lines. A body's octets are taken as they are, whatever encoding the String has.
- `observe_message` takes `ProducedMessage`s, so a test records what its producer returns. `description:` is a
  required keyword.
- **`source`** is the test file, which `use_shape_recorder` gives. A `ShapeRecorder.new` of your own is given
  `source: __FILE__`. A source that names a file is written as its
  path from the working directory, with `/`, so it is the same on every machine. `finish` with none raises an
  `ArgumentError`: a source guessed from the caller could be a helper's file, and two test files with one
  source would each replace what the other recorded.
- Defaults: `shapes` and `.janus/evidence`, under the working directory. A project ignores `.janus`.

## Test-framework integration

`require "pact_janus/rspec"` or `require "pact_janus/minitest"`, in place of `pact_janus`
([ADR 0140](../../Documentation/decisions/0140-finalise-a-ruby-suite-after-its-group-or-its-run-and-raise-a-blocks-failed-expectations-inside-it.md)).
The gem depends on neither. RSpec is 3, and Minitest 5.25 or later, 6 included.

```ruby
RSpec.describe OrderClient do
  include PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"

  it "gets an order" do
    janus.execute(get_order) { |mock| expect(OrderClient.new(mock.url).get(42).id).to eq(42) }
  end
end
```

- **`use_janus`**, with `Janus.new`'s arguments, makes the group's or class's one `Janus`, called `janus` in its
  tests, in the group or class itself, and in a group nested in it. It is finalised for you:
  - **RSpec** finalises it in `after(:context)`, after the group's last example. A withheld contract is an error
    "outside of examples", and fails the run.
  - **Minitest** has no hook for a class's last test, so it is finalised after the run's. A withheld contract is
    written to standard error after Minitest's summary, and the run exits 1.
- **`each_variant(interaction) { |mock, variant| … }`**, in the group or class, makes each variant the engine
  selects a test of its own, named `label [id]` or `base`. The block is a test's: it sees `let`s, instance
  variables and helpers. In a `Minitest::Test` the tests are numbered as `Minitest::Spec`'s are, and in a
  `describe` they are its `it`s. It starts the engine as the file loads, since only the engine knows the
  variants. Another framework has `janus.variants(interaction)`, each with a `name` and a `run`.
  - Running one variant's test alone leaves the others unreported, so that run writes no contract and says so.
- **`use_shape_recorder`**, with `ShapeRecorder.new`'s arguments, makes the group's or class's recorder, called
  `shape_recorder`. The test file is its `source`, and it is finished where a `Janus` is finalised.
- **`aggregate_failures` works inside a block.** RSpec would hold a failed expectation until the example ends,
  after the engine had been told that the variant passed. A block's failures are gathered as RSpec gathers
  them, and raised when the block ends. A provider's handler is run the same way. It is so with
  `require "pact_janus"` alone, too.
- **`skip` inside a block** skips the test, as it does outside one. The variant is not reported, so the
  contract is withheld and the run fails: a skipped interaction is not a verified one.
- **`include PactJanus::Shapes` is safe in a test class.** Minitest's runner calls `time` on a test, and
  rspec-mocks has a `boolean` matcher. Called with no argument, those two shapes are the framework's own.
- **In parallel.**
  - Under `parallelize_me!`, threads share one `Janus`.
  - Rails' `parallelize` forks. Each worker starts its own engine when a test first needs one, and finalises
    its part, which the engine merges into the one contract (ADR 0065). A contract withheld in a worker fails
    the run.
  - An engine cannot be shared across a fork, and a test that tries is told so. `each_variant` starts it before
    the fork, so a run whose classes use it has `parallelize(workers: 1)`.
- **Another framework** calls `janus.finalise` in its own after-all hook. The provider side needs no
  integration: a `Verifier` is called in any test.

## Logging

- **The standard library's `Logger`**, or anything with its methods, given as `logger:` (`Rails.logger`, say).
  The engine then runs with `JANUS_LOG_FORMAT=json`, at the most detailed level the Logger shows, and each
  of its events is logged at its own level, as `target: message key=value` (ADR 0061).
- **Without one**, the engine's standard error is the test's, from `warn` up.
- A `RUST_LOG` that is set wins, either way.
- The SDK's own lines go to the same place, beginning `pact-janus:`. A request the mock matched is at `debug`,
  and any other at `warn`.

## Packaging and distribution

- One gem, `pact_janus`, with the module `PactJanus`, for Ruby 3.2 and later. It depends on no other gem, and
  uses only the standard library. It graduates into pact-ruby.
- **The pact gem's facade is a gem of its own**, `pact_janus_facade`, in `facade/`, whose files answer to
  `require "pact/rspec"`, so a suite moves by its `Gemfile` alone
  ([ADR 0142](../../Documentation/decisions/0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md)).
  Its gemspec is beside the SDK's, so that one `glob:` finds both, and it has the SDK's version. It reaches the
  engine through `PactJanus::PactSession`, its own class in the SDK's namespace, where the private `Engine` is,
  which the thinness audit counts in the facade layer.
- **Released on a GitHub release of its own**, tagged `ruby-sdk/v<version>`, and depended on through that tag, not
  from RubyGems until it graduates
  ([ADR 0141](../../Documentation/decisions/0141-release-the-ruby-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)):
  `gem "pact_janus", git: "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"`.
- **The engine is not in it.** It runs `janus-engine`: the `engine:` option's, else `JANUS_ENGINE`'s, else the
  release `lib/pact_janus/engine/pin.rb` names, fetched on first use into `JANUS_ENGINE_CACHE` (or the user
  cache's `pact-janus/engines`, which every SDK shares), from `JANUS_ENGINE_MIRROR` when it is set, and
  refused unless its SHA-256 is the pinned one. `open-uri` fetches it, so `http_proxy` and `https_proxy` are
  honoured.

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| (none) | | |
