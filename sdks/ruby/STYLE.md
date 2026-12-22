# Ruby SDK style guide

Filled in from the skeleton at
[`Documentation/specs/sdk-specification/examples/style-guide-skeleton.md`](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md),
per SDK spec §5. This file records how the
[behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json) is
*expressed* in Ruby; it never changes what a primitive means. Where the two disagree, the behavioural
specification wins. The SDK's design is
[ADR 0139](../../Documentation/decisions/0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md).
It implements the consumer side (S6.1b2). The provider side is S6.1b3's, and its primitives are not here yet.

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
  | `literal` | no call site: any plain value where a shape goes |
  | `json`, `content`, `header-list`, `path-template`, `integer`, `number`, `decimal`, `string`, `boolean`, `datetime`, `date`, `time`, `regex`, `any-of`, `one-of`, `optional`, `nullable`, `forbidden`, `generated`, `each-like` | module functions of `PactJanus::Shapes`: call them on it, or `include` it, which makes them private methods of the test |

- **Files.** `lib/pact_janus/generated/` is the bindings, written by `tools/bindings` and never edited, over
  the hand-written `document.rb`. `lib/pact_janus/engine.rb` and `engine/` are the embedding, with the pin
  `tools/engine-pin` writes. The rest is the idiomatic layer.
- **The bindings stay inside**, but for the results an error or `finalise` carries (`InteractionResult`,
  `VariantResult`, `RefusedInteraction`, `ErrorLayer`), which are the engine's as it sent them.
  `Variant#descriptor` is the engine's Hash.

## The async model

- **Blocking.** Every call blocks its thread until the engine answers.
- **While a block runs**, a thread reads the mock's exchanges every 100 ms and logs them (ADR 0084), and
  once more when the block ends.
- **Several threads may share one `Janus`**, as Minitest's `parallelize_me!` has them do: one engine, one
  session and one mock between them. Exchanges with the engine go one at a time.
- **What a block may do.**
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

## Test-framework integration

S6.1b4's: RSpec with a variant as an example of its own, and Minitest. Until then a suite shares one `Janus` and
finalises it after its last test, in `after(:context)` or `Minitest.after_run`.

RSpec's `aggregate_failures` does not raise inside a block: a failed expectation is held until the example
ends, so `execute` sees the variant pass. Until S6.1b4, do not wrap `execute` in it.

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
- It is not released yet (S6.1b5), and will never be pushed to RubyGems before it graduates.
- **The engine is not in it.** It runs `janus-engine`: the `engine:` option's, else `JANUS_ENGINE`'s, else the
  release `lib/pact_janus/engine/pin.rb` names, fetched on first use into `JANUS_ENGINE_CACHE` (or the user
  cache's `pact-janus/engines`, which every SDK shares), from `JANUS_ENGINE_MIRROR` when it is set, and
  refused unless its SHA-256 is the pinned one. `open-uri` fetches it, so `http_proxy` and `https_proxy` are
  honoured.

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| `verifier`, `state-handler`, `request-filter`, `message-producer`, `verify`, `shape-recorder`, `observe`, `observe-message`, `finish-recording` | not implemented | S6.1b3. The conformance report names them (ADR 0125) |
