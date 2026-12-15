# Rust SDK style guide

Filled in from the skeleton at
[`Documentation/specs/sdk-specification/examples/style-guide-skeleton.md`](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md),
per SDK spec §5. This file records how the
[behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json) is
*expressed* in Rust; it never changes what a primitive means. Where the two disagree, the behavioural
specification wins. The SDK's design is [ADR 0124](../../Documentation/decisions/0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md);
it implements the consumer side (S6.1a2), and the provider side is S6.1a3's.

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

- **Modules.** `src/generated/` is the bindings (`pact_janus::generated::<set>`), written by
  `tools/bindings` through typify and never edited. `src/engine/` is the embedding: the `FramePipe` trait,
  `SubprocessPipe`, the engine's release resolution and its generated pin. The rest is the idiomatic layer,
  re-exported from the crate root and `pact_janus::shapes`.
- **Generated types stay inside**, but for two deliberate exceptions: `Variant::descriptor()` is the
  engine's `VariantDescriptor`, and `Finalised` and the error types carry its `VariantResult`s and
  `InteractionResult`s unchanged. Everything else a user touches is the SDK's own.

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

## Test-framework integration

- Rust's built-in test harness has no dynamic tests, so `execute` runs every variant inside the one
  `#[test]` and its `VariantsFailed` names each that failed. A variant is still a test of its own to
  the engine, which reports each by its id; `Variant::display_name()` is the label and id a test prints.
- There is no fixture hook to run `finalise` for you: a test calls it, and dropping a `Janus` that has
  not finalised ends its engine without writing anything. A file whose tests share one `Janus` holds it
  in a `static` (`LazyLock<Janus>`) and finalises in the last test, or writes one `Janus` per test, whose
  contracts the engine merges into one file (ADR 0065).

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
- **The engine is not linked.** The crate runs `janus-engine`: `Config::subprocess` names one, else
  `JANUS_ENGINE`, else the release `src/engine/pin.rs` names, fetched on first use into
  `JANUS_ENGINE_CACHE` (or the user cache's `pact-janus/engines`), from `JANUS_ENGINE_MIRROR` when it is
  set, and refused unless its SHA-256 is the pinned one. `pin.rs` is written by `tools/engine-pin` with the
  TypeScript copy, and never edited by hand.
- The HTTP client the fetch uses is `ureq` on `rustls` with `ring`, so the crate builds with no C toolchain.

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| `datetime`, `date`, `time`, `each-like`, `generated`, `variant-cases`, `path-template` | an optional role is a second function (`datetime_formatted`, `each_like_bounded`, `generated_with`, `variant_cases_or`, `path_template_alone`) | Rust has no default or optional arguments; the documents each pair produces are the specification's |
| `regex` | a compiled pattern is refused at compile time, not at the call | `regex::Regex` cannot say which flags it was built with, so no call could check them; the type system refuses all of them, and the case `translation/regex-flags-refused` reads the compiler's error (ADR 0125) |
| `content`, `header-list`, `when-variant`, `variant-cases` | written in a slot that does not take one is a compile error, not a refusal at the call | a type that converts only into the slots that take it is the refusal Rust spells; each has a `compile_fail` doctest |
| `message-contents` | metadata with no members is left out, not written as `{}` | a `MessageSlots` with no `metadata` call has nothing to write, and none of the conformance cases tells the two apart |
