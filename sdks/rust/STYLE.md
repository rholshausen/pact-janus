# Rust SDK style guide

Filled in from the skeleton at
[`Documentation/specs/sdk-specification/examples/style-guide-skeleton.md`](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md),
per SDK spec §5. This file records how the
[behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json) is
*expressed* in Rust; it never changes what a primitive means. Where the two disagree, the behavioural
specification wins. The SDK's design is [ADR 0124](../../Documentation/decisions/0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md);
it implements the consumer side (S6.1a2) and the provider side (S6.1a3,
[ADR 0126](../../Documentation/decisions/0126-a-rust-verification-runs-on-a-thread-of-its-own-and-its-handlers-on-the-callers.md)).

## Naming and module layout

- **Case.** Primitive ids become snake_case functions: `each-like` → `each_like`, `any-of` → `any_of`,
  `path-template` → `path_template`, `header-list` → `header_list`. `regex`, `string` and `boolean` are not
  reserved in Rust, so every helper has its primitive's own name.
- **Optional roles are a second function, not an `Option` argument.** Rust has no default arguments, and
  `datetime("2024-01-01T00:00:00Z", None)` reads worse than the call it stands for. `datetime_formatted`,
  `date_formatted` and `time_formatted` take the format; `each_like_bounded` takes `Bounds::default().min(0)`;
  `generated_with` takes the generator's configuration; `variant_cases_or` the default value;
  `path_template_alone` a template with no example; `given_with` a state's parameters.
- **A primitive with an empty `signature`** is a function, `forbidden()`, never a constant, so every
  helper reads the same at a call site.
- **Where each primitive lives.**

  | Primitive(s) | Rust |
  |---|---|
  | `janus` | `Janus::new(consumer, provider)`, or `Janus::with_config(consumer, provider, Config::default()...)` |
  | `interaction` | `janus.interaction(description)` → `Interaction` |
  | `given` | `.given(name)`, and `.given_with(name, [("id", Param::from(42))])` for parameters |
  | `request`, `response` | `.request(\|r\| r.method("GET").path("/orders/42"))`, `.response(\|r\| r.status(200).body(...))`: closures over a part builder, as the JVM SDK's lambdas |
  | `when-variant`, `variant-cases` | `pact_janus::when_variant`, `variant_cases`, `variant_cases_or`, written as a parameter's value. A `VariantBinding` converts into a `Param` and into nothing else, so it cannot be nested in another parameter's value or written where a shape goes |
  | `exclude` | `.exclude([("status", "SHIPPED"), ("shippedAt", "absent")], reason)`: an array of pairs keeps the order written |
  | `message` | `janus.message(description)` → `Message` (ADR 0068) |
  | `message-contents`, `message-request` | `.contents(\|m\| m.metadata("kind", "order").body(...))`, `.request(\|m\| ...)` |
  | `execute` | `janus.execute(&interaction, \|mock, variant\| { ... })`, and `execute_async` (below); for a message, the closure is handed a `&ReceivedMessage` |
  | `finalise` | `janus.finalise()` |
  | `literal` | no call site: any plain value where a template goes, or `template!({ ... })` for a document |
  | `json`, `content`, `header-list`, `path-template`, `integer`, `number`, `decimal`, `string`, `boolean`, `datetime`, `date`, `time`, `regex`, `any-of`, `one-of`, `optional`, `nullable`, `forbidden`, `generated`, `each-like` | functions in `pact_janus::shapes`, for `use pact_janus::shapes::*` |
  | `verifier` | `Verifier::new(provider_url, Source::pacts([..]))`, or `Source::broker(json!({..}))` or `Source::urls(json!({..}))`; then `.options(..)`, `.transport(..)`, `.config(path)`, `.components(..)`, `.plugin_bridge(program)`, `.subprocess(..)`, `.engine(..)` |
  | `state-handler` | `.state(name, \|params\| ..)`, `.state_with_teardown(name, setup, teardown)`, and `state_async`, `state_async_with_teardown` |
  | `request-filter` | `.request_filter(\|request\| ..)`, and `.request_filter_changing(["headers", "query"], \|request\| ..)` |
  | `message-producer` | `.message(description, \|request\| ProducedMessage::json(..))`, and `message_async` |
  | `verify` | `.verify()`, and `.verify_async().await` (below) |
  | `shape-recorder` | `ShapeRecorder::new(provider)`, then `.shape_dir(..)`, `.evidence_dir(..)`, `.source(..)`, `.policy(..)`, `.subprocess(..)`, `.engine(..)` |
  | `observe` | `recorder.observe(\|r\| r.method("GET").path(path_template_alone("/orders/{id}")), response, Observation::new())`: the operation is a request builder's slots |
  | `observe-message` | `recorder.observe_message(\|m\| m.metadata("queue", "orders.placed"), &message, MessageObservation::described(description))` |
  | `finish-recording` | `recorder.finish()` |

- **Modules.** `src/generated/` is the bindings (`pact_janus::generated::<set>`), written by
  `tools/bindings` through typify and never edited. `src/engine/` is the embedding: the `FramePipe` trait,
  `SubprocessPipe`, the engine's release resolution and its generated pin. The rest is the idiomatic layer,
  re-exported from the crate root and `pact_janus::shapes`.
- **Generated types stay inside**, but for three deliberate exceptions: `Variant::descriptor()` is the
  engine's `VariantDescriptor`, `Finalised` and the error types carry its `VariantResult`s and
  `InteractionResult`s unchanged, and `observe` returns its `ObserveResponseResult`. Everything else a
  user touches is the SDK's own.

## The async model

- **Blocking.** Every call that talks to the engine blocks its thread until the engine answers. Rust's
  test harness runs a `#[test]` on a thread of its own, and the subprocess pipe is serial anyway, so an
  `async` core would cost every user a runtime for nothing. `Janus` is `Send + Sync`, and its state is
  behind mutexes it does not hold while a closure runs.
- **The closure** is `FnMut(&Mock, &Variant) -> R`, `R` a `Verdict`: `()` or `Result<(), E: Display>`, so
  a closure may use `?` on its own client's errors. A returned `Err` fails the variant with the error's
  text, and so does a panic, which `execute` catches, reports as `the test panicked: <message>`, and does
  not rethrow: an `assert_eq!` inside a closure fails that variant, and the others still run.
- **`execute_async`** takes an `AsyncFnMut` closure, for a test with a runtime of its own
  (`#[tokio::test]`). The engine's operations still block, for a frame's round trip, and the closure is
  awaited on the caller's task. A panic while it is polled fails the variant, as in `execute`.
- **While a closure runs**, a thread polls `events/poll` every 100 ms and logs each exchange the mock
  saw (ADR 0084), and drains once more when the closure returns.

- **A verification** is one run, seconds or minutes long, that calls back into the test: the engine
  sends requests to the provider and POSTs hook contexts to the handlers. So the run is driven on a
  thread of its own, and each hook call is handed back to the caller, which runs the handler and answers
  it (ADR 0126). `verify_async` awaits the run without blocking the caller's runtime, so a provider served
  on it keeps answering, and calls each handler, and awaits each async one, on the caller's task, where
  that runtime's timers and sockets work. `verify` is the same run with the caller's thread parked while
  nothing is ready, and its handlers called on that thread. A handler need be neither `Send` nor
  `'static`: a `Verifier<'h>` may borrow what its handlers use from the test.

## The error surface

- **One error type**, `pact_janus::Error`, non-exhaustive:
  - `Engine(Box<JanusError>)`: any engine error (engine-protocol spec §10), with `code`, `category`,
    `message`, `details` and `context` as the engine gave them, and `problems` for `interaction-invalid`
    and `contract-invalid`. One variant whatever the code, since the vocabulary is open: match on `code`.
  - `VariantsFailed`: `execute` ran every variant and the engine did not verify at least one. It names
    each by label and id, with the result the engine answered its report with (ADR 0064) and the
    closure's own failure. Its `Display` is what a failing test prints.
  - `ContractWithheld`: `finalise` wrote no contract, naming every variant that failed and every
    interaction the engine refused.
  - `VerificationFailed`: `verify`'s run ended `failed`. It carries the `VerificationResult` and names
    each failed result that is not pending, with its mismatches.
  - `Read`: a pact named to `verify` could not be read, before any engine was started.
  - `EngineNotStarted`: no engine could be started or fetched, saying how to get one.
  - `Embedding`: the engine stopped answering or broke the framing.
- **A test returns it.** `#[test] fn t() -> Result<(), pact_janus::Error>`, with `janus.execute(..)?`,
  fails the test with the `Debug` of the error, which is its `Display`.
- **Refusals the type system can make are compile errors** (ADR 0125): a `Content` anywhere but a body, a
  `header_list` anywhere but a header, a float as a header's or a query's value, a `VariantBinding`
  inside another parameter, and a `regex::Regex` as a pattern. Each is a `compile_fail` doctest beside the
  type that refuses it. `regex` takes a `Pattern`, which only text implements, and a `Regex`'s error
  says why: its flags are not in its text, so the pattern would lose them. Write them in the pattern as
  `(?i)`.
- **Refusals it cannot make are panics at the call**, with `#[track_caller]`, so the panic points at the
  test's line: `any_of` with no options, `variant_cases` with no cases, a second generator on a value, a
  generator on a node that is not one value, a header declared twice under one lower-cased name, a
  float that is `NaN` or infinite, an integer beyond what JSON reads exactly as a header's value. These are
  programming errors in a test, not outcomes of one. Whether a shape is valid is the engine's to say,
  through `interaction-invalid`.

## Provider verification

- `Verifier::new(provider_url, source)` takes the one source a verification has; there is no second to
  give. The run's `options`, the HTTP transport's `transport` options and a `Source::broker` or
  `Source::urls` are `serde_json::Value` objects keyed as the protocol spells them
  (`"consumer-version-selectors"`, `"provider-version"`), passed as given; anything but an object panics at
  the call. `config` and `plugin_bridge` take paths, resolved against the working directory when they
  have no root; without `plugin_bridge`, `JANUS_PLUGIN_BRIDGE` names the bridge (ADR 0112).
- Each handler is a closure over owned data. A state handler gets the state's parameters as a
  `Map<String, Value>`, a request filter the request, a member per slot, and a producer today's request
  for the message. What a state handler or filter returns is a `Handled`: `()` for nothing, an object
  (a `Map`, or a `Value` that is one) for provider-state values or the changed request, an `Option` of
  either, or a `Result` of any of them. An `Err` fails the handler with its text; a `StateUnsupported`,
  alone or boxed as `Box<dyn Error>`, says the handler cannot reach its state instead. A producer returns
  a `ProducedMessage` (`json(value)`, `text(..)` or `bytes(..)`, then `.content_type(..)` and
  `.metadata(name, value)`), or a `Result` of one. A handler that panics failed, saying `the handler
  panicked: <message>`.
- `verify` returns the `VerificationResult` (`status`, `summary`, `results`, `warnings`) for `verified` and
  `filtered` runs; a test that must not pass a filtered run checks `status`.
- The run's report, which the engine lays out, is written with `println!` as it arrives (ADR 0059), so
  the test harness shows it when the test fails, or with `--nocapture`.

## Recording a provider shape

- `ShapeRecorder::new(provider)`, its options, then `observe` and `observe_message` per answer, and
  `finish`, which answers the path the engine wrote, or `None` when nothing was observed. `observe` and
  `observe_message` take `&self`, so tests may share one recorder.
- An operation is written as a request's slots are, on the request builder `request` uses, and a
  message's on `MessageSlots`, so the shape helpers and the literal rule are the consumer side's.
- A response is a `RecordedResponse` (`RecordedResponse::new(200).header(name, line).body(octets)`), or
  any `http::Response<B>` whose body is bytes (`B: AsRef<[u8]>`), the type the Rust HTTP stack shares.
  It does not carry its request: `Observation::request(method, path)` names it. `observe` with an
  operation it cannot describe and no `Observation::description` panics at the call.
- Defaults: the shape directory is `shapes` under the working directory; the evidence directory is
  `janus/evidence` in the build's target directory, so `cargo clean` clears stale counts; the source is
  the test running on the thread that made the recorder, as libtest names it, under its test target's name
  (`orders::records_an_order`). Rust's test harness has no hook after a file's tests, so a recorder is
  made and finished in one test, or names its `source` itself. `finish` with no source panics.

## Builder ergonomics

- A **fluent chain**, by value: `janus.interaction(..).given(..).request(|r| ..).response(|r| ..)`. Each
  method takes `self` and returns it, so a chain is one expression and an interaction can be bound and
  passed to `execute` by reference. Calling `request` or `response` again replaces that part. A member
  not called produces no slot.
- **Plain values are the literal rule.** A `Template` is a shape helper's result, a `serde_json::Value`, a
  scalar, `()` (null), an `Option` (`None` is null), a `Vec` or array, or an `IndexMap`, each compiled
  by the behavioural spec's `literal` rules. The SDK tells a helper's result from data by its Rust type,
  never by looking inside a map.
- **`template!`** is the document literal: `template!({ "id": integer(42), "items": [1, 2] })`, whose
  values are any expression that converts into a `Template`, and whose keys are literals or `(expr)`. It
  keeps members in the order written, as `serde_json::json!` would not let a shape helper's result in.
- Headers and query parameters follow the name-to-list rule exactly: a string → `equality` over
  `[value]`, a `Vec` → `equality` over the list, a `Shape` → `each-like` of it, bounded at one value.
  Header names are lower-cased; query names are kept as written. `header_list([...])` (ADR 0082) is
  `http:list`, and only a header takes one.
- `content(media_type, document)` returns a `Content`, which converts into a `Body` and into nothing else.
- **A multipart body** is `content` with the multipart component's document: an object of part names,
  each an array of parts, each part its `headers` (names lower-case), `filename` and `body` (ADR 0040).
  A part's `body` is read by its own `content-type` header. A mock or a test's message is written at the
  boundary the type names; an arrival is split at the boundary its label names (ADR 0133), so a
  consumer whose parser needs one boundary pins it, here on the message's `contentType`. A producer
  returns the octets labelled with their type, boundary included. `live/multipart-message` is this case,
  and the pact_consumer facade's `body(bytes, content_type)` cannot carry its shapes.

  ```rust
  let bundle = janus.message("a test case bundle").contents(|m| {
    m.metadata("contentType", "multipart/form-data; boundary=BUNDLE").body(content(
      "multipart/form-data; boundary=BUNDLE",
      template!({ "testcase": [{
        "headers": { "content-type": "text/plain" },
        "filename": "cases.yaml",
        "body": regex("marker:\\s*v1", "marker: v1"),
      }] }),
    ))
  });
  // The provider's test:
  verifier.message("a test case bundle", move |_| {
    ProducedMessage::bytes(octets.clone()).content_type("multipart/form-data; boundary=BUNDLE")
  });
  ```

## Test-framework integration

The frameworks are libtest's `#[test]` and tokio's `#[tokio::test]`, which `cargo test` runs alike
([ADR 0127](../../Documentation/decisions/0127-a-rust-suite-is-a-test-files-shared-janus-finalised-when-its-process-exits.md));
the `framework` conformance cases run a subject under each.

- **A suite is a test file's tests**, sharing one `Janus` in a `static`, which `finalise_at_exit`
  finalises when the test process exits, after the last of them:

  ```rust
  static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new("web-app", "orders-api").finalise_at_exit());
  ```

  libtest has no after-all hook, but its process ends when its last test has, passing or not, and a
  test target is one file. A `finalise` that fails there, a withheld contract above all, is written to
  standard error after libtest's summary, and the run exits 101, as a failed test's does. A test may
  still call `finalise` itself, and the hook then has nothing left to do. Under cargo-nextest, which
  runs each test in a process of its own, each test is its own suite, whose contracts the engine
  merges (ADR 0065).
- **A variant runs inside the test that called `execute`**: the harness has no tests registered at run
  time, so `execute` runs every variant in the one `#[test]`, and its `VariantsFailed` names each that
  failed. A variant is still a test of its own to the engine, which reports each by its id;
  `Variant::display_name()` is the label and id a test prints.
- **Tests run in parallel**, on threads of libtest's, so a shared `Janus` is `Sync`: its tests open one
  engine, one session and one mock between them, whichever starts first.
- Under `#[tokio::test]`, `execute_async` awaits the closure on the test's runtime, and `verify_async` a
  provider served on it.
- A `Janus` that is not finalised at exit and not finalised by a test ends its engine when dropped,
  writing nothing.

## Logging

- **`tracing`.** When the test has installed a subscriber (`tracing::dispatcher::has_been_set()`), the
  engine runs with `JANUS_LOG_FORMAT=json`, and each of its events is re-emitted under the target
  `pact_janus::engine` at its own level, as `target: message key=value` (ADR 0061). Its `RUST_LOG`
  becomes the most detailed level the subscriber enables for that target, unless `RUST_LOG` is already
  set, which wins.
- **No subscriber**, the engine's standard error is inherited, at `RUST_LOG=warn` unless one is set.
- The SDK's own lines are under the target `pact_janus`: each exchange the mock saw, a matched one at
  `debug` and the rest at `warn`, so a request the mock rejected is in the test's output while it runs.

## Packaging and distribution

- One crate, `pact_janus`, incubating in `sdks/rust/` as a Cargo workspace of its own, depending on
  nothing in the engine's (ADR 0124 decision 2). It graduates into pact-reference, beside `pact_consumer`.
- **Released on a GitHub release of its own**, tagged `rust-sdk/v<version>`, and depended on through
  that tag:
  `cargo add --dev pact_janus --git https://github.com/rholshausen/pact-janus --tag rust-sdk/v<version>`
  ([ADR 0128](../../Documentation/decisions/0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)).
  The release also carries `pact_janus-<version>.crate`, for a build that vendors its dependencies. It is
  not on crates.io, and `publish = false` keeps it off. `sdks/rust/release-check/` is a crate outside
  the SDK that the release workflow depends on it from, as a user does, before publishing.
- **The engine is not linked.** The crate runs `janus-engine`: `Config::subprocess` names one, else
  `JANUS_ENGINE`, else the release `src/engine/pin.rs` names, fetched on first use into
  `JANUS_ENGINE_CACHE` (or the user cache's `pact-janus/engines`), from `JANUS_ENGINE_MIRROR` when it is
  set, and refused unless its SHA-256 is the pinned one. `pin.rs` is written by `tools/engine-pin` with the
  TypeScript copy, and never edited by hand.
- The HTTP client the fetch uses is `ureq` on `rustls` with `ring`, so the crate builds with no C toolchain.
- **pact_consumer's facade is a crate of its own**, `pact_janus_consumer` in `sdks/rust/consumer/`, in the
  SDK's workspace, released from the SDK's tag at its version. Its library is named `pact_consumer`, so a
  suite moves by renaming its dependency, `pact_consumer = { package = "pact_janus_consumer", git = ...,
  tag = ... }`, and changes no source. Its builders are pact_consumer's, ported over `pact_models`, which
  it depends on (and which builds Oniguruma from C, as it did for pact_consumer); a user of the SDK alone
  does not build it. It reaches the engine through `pact_janus::__facade`, a hidden module the thinness
  audit counts in its layer
  ([ADR 0129](../../Documentation/decisions/0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)).
- **pact_verifier's facade is another**, `pact_janus_verifier` in `sdks/rust/verifier/`, whose library is
  named `pact_verifier`, released the same way. A call to `verify_provider_async` is one run of the SDK's
  `Verifier`, through `__facade`'s verifier functions. Its executors are the run's hooks, and a mismatch is
  the engine's
  ([ADR 0132](../../Documentation/decisions/0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md)).

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| `datetime`, `date`, `time`, `each-like`, `generated`, `variant-cases`, `path-template` | an optional role is a second function (`datetime_formatted`, `each_like_bounded`, `generated_with`, `variant_cases_or`, `path_template_alone`) | Rust has no default or optional arguments; the documents each pair produces are the specification's |
| `regex` | a compiled pattern is refused at compile time, not at the call | `regex::Regex` cannot say which flags it was built with, so no call could check them; the type system refuses all of them, and the case `translation/regex-flags-refused` reads the compiler's error (ADR 0125) |
| `content`, `header-list`, `when-variant`, `variant-cases` | written in a slot that does not take one is a compile error, not a refusal at the call | a type that converts only into the slots that take it is the refusal Rust spells; each has a `compile_fail` doctest |
| `message-contents` | metadata with no members is left out, not written as `{}` | a `MessageSlots` with no `metadata` call has nothing to write, and none of the conformance cases tells the two apart |
| `verifier` | a second source is a compile error, not a refusal at the call | `Verifier::new` takes one `Source`, so none names two (ADR 0126 decision 6) |
| `observe-message` | a missing description is a compile error, not a refusal at the call | `MessageObservation::described` is the only way to make the options (ADR 0126 decision 6) |
| `shape-recorder` | the default source is the running test, not its file | libtest runs nothing after a file's tests, so a recorder is finished in the test that made it (ADR 0126 decision 9) |
