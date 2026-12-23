# JVM (Java 17) SDK style guide

Filled in from the skeleton at
[`Documentation/specs/sdk-specification/examples/style-guide-skeleton.md`](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md),
per SDK spec §5. This file records how the
[behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json) is
*expressed* in Java; it never changes what a primitive means. Where the two disagree, the behavioural
specification wins. The SDK was written from the specification alone, without reading the TypeScript
SDK (plan task 6.3); what that turned up is in
[`Documentation/jvm-sdk-from-spec-report.md`](../../Documentation/prototype/jvm-sdk-from-spec-report.md).

## Naming and module layout

- **Case.** Primitive ids become lowerCamelCase Java methods: `each-like` → `eachLike`, `any-of` →
  `anyOf`, `one-of` → `oneOf`. `boolean` is a Java keyword, so it is `bool` (see Deviations).
- **A primitive with an empty `signature`** is a no-argument static method, not a constant —
  `Shapes.forbidden()`, never a `Shapes.FORBIDDEN` field. SDK spec §3.2 requires the style guide to
  say which, because no conformance case can see the difference. Two reasons for the method here:
  every shape helper then reads the same way at a call site, and a call returns a fresh `ShapeNode`,
  where a shared constant would be an aliasing hazard — `ShapeNode` is documented as immutable but
  is not defensively copied.
- **Where each primitive lives.**

  | Primitive(s) | Java |
  |---|---|
  | `janus` | `Janus.of(consumer, provider[, JanusOptions])` |
  | `interaction` | `janus.interaction(description)` → `Interaction` |
  | `given`, `request`, `response` | `Interaction.given(...)`, `.request(r -> ...)`, `.response(r -> ...)` |
  | `when-variant`, `variant-cases` | static methods on `io.pact.janus.sdk.VariantBinding`, written as a `given` parameter's value: `given("an order exists", map("shipped", whenVariant("shippedAt", "present")))`. Not on `Shapes`, because a binding is not a shape and is refused wherever a shape is expected |
  | `exclude` | `Interaction.exclude(when, reason)` and `MessageInteraction.exclude(when, reason)`, `when` a `List` of `Map.Entry<String, String>`, dimension to point: `exclude(List.of(entry("status", "SHIPPED"), entry("shippedAt", "absent")), "the service dates a shipped order")`. `Map.entry` keeps the JDK's own pair type, and a `List` the order written; a `Map` would not keep it under `Map.of` |
  | `message` | `janus.message(description)` → `MessageInteraction` (ADR 0068) |
  | `message-contents`, `message-request` | `MessageInteraction.contents(m -> m.metadata(..).body(..))`, `.request(m -> ...)`, lambda-configured `MessageSlots`; `given` as an interaction's |
  | `execute` | `janus.execute(interaction, (mock, variant) -> ...)`; for a message, `janus.execute(message, (received, variant) -> ...)` |
  | `finalise` | `janus.finalise()`; run for you by `JanusExtension` |
  | `literal` | no call site: any plain value where a shape is expected |
  | `json`, `integer`, `number`, `decimal`, `string`, `boolean`, `datetime`, `date`, `time`, `regex`, `any-of`, `one-of`, `optional`, `nullable`, `forbidden`, `each-like` | static methods on `io.pact.janus.sdk.Shapes`, for `import static io.pact.janus.sdk.Shapes.*` |

- **Modules.** Gradle project `:bindings` (package `io.pact.janus.bindings.<set>.v1`) is generated and
  never edited. Project `:sdk` is the idiomatic layer: package `io.pact.janus.sdk` (the DSL, `Janus`,
  the JUnit extension) and `io.pact.janus.sdk.engine` (the embedding seam: `Embedding`, `FramePipe`,
  `SubprocessEmbedding`).
- **Generated types stay inside.** The SDK builds and reads protocol documents only through the
  bindings (`InteractionSpec`, `Shape`, `Create`, `VariantsResult`, `FinaliseResult`, …) and never
  hand-writes a frame. Its public surface shows the user its own small types (`ShapeNode`, `Mock`,
  `Variant`, `JanusEngineException`) instead. The two exceptions are deliberate:
  `Interaction.toSpec()` returns the generated `InteractionSpec`, so a test can inspect exactly the
  document `execute` submits, and `ContractWithheldException.results()` returns the engine's
  `InteractionResult`s unchanged.

## The async model

- **Blocking.** Every call that talks to the engine blocks the calling thread until the engine has
  answered. That is what JUnit tests, and most JVM test code, expect, and the subprocess pipe is serial
  anyway. No `CompletableFuture` appears in the API.
- **The closure** (`VariantTest`: `void run(Mock mock, Variant variant) throws Exception`) is
  synchronous too: `execute` calls `serve-variant`, then the closure, and waits for it to return or
  throw before arming the next variant. Anything the closure throws (a checked exception, an
  `AssertionError`, any `RuntimeException`) fails that variant. It is caught, recorded and rethrown
  inside one `ExecuteFailedException` after every variant has run. The SDK never swallows it.
  `VirtualMachineError`s (`OutOfMemoryError` and the like) are not caught. A closure that wants to
  test async client code joins its own futures before it returns.
- **A message's closure** (`MessageTest`: `void run(ReceivedMessage message, Variant variant) throws
  Exception`) is the same, handed the variant's message instead of a mock. `ReceivedMessage` has
  `body()` (a copy of the octets), `contentType()` and `request()` as `Optional`s, `metadata()`, and
  `text()`, `json()` and `json(Class<T>)` reading the body. The JVM SDK's `Message` is what a
  provider's producer returns, so the consumer's type is named for what it was handed.
- `Janus` synchronises its own methods, and it does not hold the lock while the closure runs.

## The error surface

- **Engine errors** (engine-protocol spec §10), whatever the code or category, are one type:
  `JanusEngineException` (unchecked), with `operation()`, `code()`, `category()`, `engineMessage()`,
  `details()` (the engine's map, unchanged), and two typed accessors for the conventions §10.2
  fixes: `problems()` (`interaction-invalid`/`contract-invalid`: `Problem(pointer, message)`,
  verbatim) and `supported()` (`protocol-version-unsupported`). One type, not a subclass per code,
  because the code vocabulary is open: a code this SDK has never heard of still arrives named, and
  a `switch` on `code()` degrades better than a `catch` on a class that does not exist yet. `details`
  stays a generic map for the same reason. Only the two conventions the protocol itself fixes get
  typed accessors.
- **Pipe failures** (engine missing, crashed, wrote something that is not a frame) are
  `JanusEmbeddingException`. They are not engine errors, because the engine could not answer. A
  `malformed-frame` with an empty id is one it did answer: the engine could not read the request, one
  whose body is nested too deep, say, and it is a `JanusEngineException` like any other.
- **Test outcomes are `AssertionError`s.** JUnit reports those as *failures*, not *errors*.
  `ExecuteFailedException` names every variant the engine did not verify by label and id, with the
  result it answered the variant's report with (ADR 0064), and chains each closure's cause (first as
  cause, the rest suppressed). `ContractWithheldException` names every interaction and variant that
  did not verify, with the engine's mismatches and its test's reason, and every interaction the engine
  refused.
- **A failed provider run** is `VerificationFailedException`, unchecked and not an
  `AssertionError`, carrying `result()` and `failures()`: the failed results that are not pending.
  A verifier naming no source, or two, is `IllegalArgumentException` from `verify()`, before
  anything is sent.
- **DSL misuse caught at the call** is `IllegalArgumentException`: a value with no JSON reading, a
  `Pattern` with out-of-band flags, a header declared twice. This is only about Java values the
  SDK cannot turn into a document at all. Shape validity is the engine's (`interaction-invalid`).

## Builder ergonomics

- A **fluent chain** for the interaction, as in the RFC: `janus.interaction(..).given(..).request(..)
  .response(..)`. The `request`/`response` options bags are **lambda-configured part builders**
  (`r -> r.method("GET").path("/orders/42").header("Accept", "application/json")`). A member not
  called produces no slot. Calling `request` (or `response`) again replaces that part.
- **Plain values are the literal rule.** Anything that is not a `ShapeNode` is compiled by the
  behavioural spec's `literal` rules: `String`/`Number`/`Boolean`/`null` → `equality`; `Map` →
  `object`, member by member; `List` → `array`, entry by entry. The SDK tells a helper's result from a
  plain map **by Java type** (`instanceof ShapeNode`), never by looking inside the map. A value with no
  JSON reading (an `Instant`, an enum, a POJO) is refused, not guessed.
- **Map literals.** `Map.of` has no encounter order, rejects `null` values, and its iteration
  order changes from one JVM run to the next. `Shapes.map("k1", v1, "k2", v2, …)` is the SDK's ordered
  map literal. It returns a plain `LinkedHashMap`, so it is data compiled by the literal rules, not a
  shape helper. Maps with no defined order are written in key order (see Deviations).
- Headers and query parameters use the name-to-list rule exactly as specified: a `String` →
  `equality` over `[value]`, a `List<String>` → `equality` over the list, a `ShapeNode` → `each-like`
  of it, bounded at exactly one value (`min` 1, `max` 1). Header names are lower-cased with `Locale.ROOT`. Query names are kept as written.
- `Shapes.content(mediaType, document)` returns a `Content`, not a `ShapeNode`: it names a whole slot,
  so `body(Object)` is the only member that accepts one, and the literal rules and the name-to-list
  rule refuse it with an `IllegalArgumentException` naming where it was written (behavioural spec
  `content`, ADR 0019). It cannot be refused at compile time without overloading `body`, and one
  `Object` parameter is what every other slot takes.
- **A multipart body** is `Shapes.content` with the multipart component's document: an object of part
  names, each a list of parts, each part its `headers` (names lower-case), `filename` and `body`
  (ADR 0040). A part's `body` is read by its own `content-type` header. A mock or a test's message is
  written at the boundary the type names; an arrival is split at the boundary its label names
  (ADR 0133), so a consumer whose parser needs one boundary pins it, here on the message's
  `contentType`. A producer returns the octets labelled with their type, boundary included.
  `live/multipart-message` is this case.

  ```java
  MessageInteraction bundle = janus.message("a test case bundle").contents(m -> m
      .metadata("contentType", "multipart/form-data; boundary=BUNDLE")
      .body(content("multipart/form-data; boundary=BUNDLE", map(
          "testcase", List.of(map(
              "headers", map("content-type", "text/plain"),
              "filename", "cases.yaml",
              "body", regex("marker:\\s*v1", "marker: v1")))))));
  // The provider's test:
  verifier.message("a test case bundle",
      request -> Message.of(bundleOctets).withContentType("multipart/form-data; boundary=BUNDLE"));
  ```
- `Shapes.headerList(Object... elements)` returns a `HeaderList`, for the same reason: it describes a
  header's field lines, so `header(name, value)` is the only member that accepts one, and a query
  value or the literal rules refuse it with an `IllegalArgumentException` naming where it was written
  (behavioural spec `header-list`, ADR 0082). Its elements are varargs, as `anyOf`'s options are, each
  spelled by the header-value rule. A `List` keeps meaning several field lines.
- `Shapes.generated(of, generator)` and `Shapes.generated(of, generator, config)` return a
  `ShapeNode`: the node `of` compiles to, copied, so the `ShapeNode` passed in is unchanged, with its
  `generator` (behavioural spec `generated`, ADR 0085). An overload without `config` is "not given";
  `config` is a `Map<String, ?>` checked for JSON-ness and written in the map's order, a `Map.of` in key
  order (see Deviations). A structural helper's result, a map or a list is refused with an
  `IllegalArgumentException` naming the operator, suggesting `optional(generated(...))` for an
  `optional` or `nullable`.
- Components are `JanusOptions.withComponents(List<Map<String, ?>>)`: the project configuration's
  own declarations, as plain maps (checked for JSON-ness, not for meaning). The SDK does not read
  `consumer.janus.yaml` — see the TypeScript style guide's reason, which is the same one.

```java
Interaction getOrder = janus.interaction("get an order")
    .given("an order exists", map("id", "42"))
    .request(r -> r.method("GET").path("/orders/42"))
    .response(r -> r
        .status(200)
        .body(json(map(
            "id", integer(42),
            "status", anyOf("PENDING", "SHIPPED", "DELIVERED"),
            "shippedAt", optional(datetime("2026-07-30T10:00:00Z")),
            "payment", oneOf("type", map(
                "card", map("type", "card", "last4", regex("\\d{4}", "1234")),
                "invoice", map("type", "invoice", "dueDate", date("2026-08-30")))),
            "items", eachLike(map("sku", string("SKU-1"), "qty", integer(1)), Cardinality.min(1))))));
```

## Test-framework integration

- **JUnit Jupiter** (the JUnit 6 BOM the bindings project already uses, same `org.junit.jupiter`
  API). Register one `JanusExtension` per test class, in a static field:
  `@RegisterExtension static final JanusExtension janus = JanusExtension.of("web-app", "orders-api");`.
  It implements `AfterAllCallback` and runs `finalise` after the class's last test, **including when a
  test failed**. A withheld contract then fails the class. A static extension field is inherited by
  `@Nested` classes, so the extension skips their `afterAll` and only the declaring class's run ends
  the session.
- **Two ways to run a closure.** `janus.execute(interaction, closure)` inside a `@Test` is the RFC's
  shape: every variant runs within one test, and the test fails once naming each failed variant.
  `janus.variants(interaction, closure)` returned from a `@TestFactory` makes **each selected variant
  its own dynamic test**, named `label [id]` (just `base` for the base variant). A failing variant
  fails only its own test, with the closure's own exception or the engine's verdict on it, and the
  engine withholds the contract. A message has both too: `execute(message, test)` and
  `variants(message, test)`. Both
  share one implementation (`Janus.begin` / `Janus.run`), so they make the same protocol calls in the
  same order.
- **Spock runs a variant per row** (staged plan S3.5): `janus.variants(interaction)` in a feature's
  `where:` block answers one `VariantRun` per selected variant, and `janus.run(variant) { mock, v -> }`
  in its body runs it: `serve-variant`, the closure, `report-variant`. A feature named `"#variant"`
  unrolls into one iteration per variant, named `label [id]`, as JUnit's dynamic tests are; a failing
  row fails with the closure's own exception or the engine's verdict. A message's variants are
  `MessageVariantRun`s, run with a `MessageTest`: a type of their own, so Groovy reads the closure as
  the one kind of test the row can run.
- **What the mock made of each request is logged while the test runs** (behavioural spec 'execute',
  engine-protocol spec §9.6): to the SLF4J logger `io.pact.janus.engine`, the engine's own, a request
  the mock rejected at `warn` (`'get an order' [base]: the request did not match`, then each mismatch)
  and one that matched at `debug`. With no SLF4J provider there is nowhere to send them, so the SDK does
  not ask the engine for them, and the engine's own warning on its stderr says it instead.
- **The contract file is the engine's to write** (ADR 0065). `finalise` sends `write`:
  `contractFile()`, made absolute, and `merge`, or `overwrite` with
  `JanusOptions.withContractOverwrite(true)`. It returns the path the engine answered and opens no
  file. Test classes recording one consumer and provider, in Gradle's forks or run in parallel, each
  with an engine of its own, merge into that one file; an interaction two of them recorded
  differently fails the second to finalise with the engine's `contract-conflict`, a
  `JanusEngineException` naming it, and the file keeps the first's. What merges is whatever the file
  held, so the contract directory is cleared before a run, as `build/` is by `clean`.
- The **engine** is started lazily by the first `execute`, and ended by `finalise`. After `finalise`
  the same `Janus` may be used again; the next `execute` starts a fresh engine and session.
- **Spock 2** needs no integration of its own, so the SDK has no Spock or Groovy dependency. A
  specification holds its `Janus` in a shared field that Spock finalises after the last feature,
  failed or not, so a withheld contract fails the specification:
  `@Shared @AutoCleanup("finalise") Janus janus = Janus.of("web-app", "orders-api")`. A Groovy closure
  is a `VariantTest`, as it is the request and response builders' `Consumer`:
  `janus.execute(getOrder) { mock, variant -> assert ... }`. A failing variant fails the feature that
  ran it; in an `expect:` block, Spock reports `ExecuteFailedException` as the cause of the condition
  that called `execute`. Conditions inside the closure need `assert`, since Spock makes conditions
  only of a block's own statements.
- **JUnit 4 is not supported.** It is legacy; a project with JUnit 4 tests runs them beside JUnit 5
  ones on the JUnit Platform's vintage engine.
- The conformance suite's framework cases hold each integration to this (ADR 0078): a consumer suite,
  a suite whose contract is withheld, and a provider test, each a JUnit class and a Spock specification
  run by the JUnit Platform in a JVM of its own, and JUnit 5's test per variant and
  `JanusProviderExtension`'s test per interaction (`conformance/cases/framework/`). `FrameworksTest`
  runs what one class cannot show: classes run at once merging into one contract.

## Provider verification

- `Verifier.forProvider(url)`, then `withPacts(paths)`, `withBroker(map)` or `withUrls(map)`, and
  optionally `withOptions(map)`, `withTransport(map)`, `withConfig(path)`, `withComponents(list)`,
  `withPluginBridge(program)` and `withEmbedding(embedding)`; then `state(name, setup)` or `state(name, setup, teardown)`,
  `requestFilter(filter)` or `requestFilter(filter, slots)`, and `message(description, producer)`;
  then `verify()` (ADR 0055, ADR 0056). `withTransport` is the HTTP transport's options beside
  `base-url` (`headers`, `client`), passed as given. `withPluginBridge` takes the path of
  `janus-plugin-bridge` as a `String`, as written, like a component's reference, so it is sent with the
  separators the test wrote; without it, `JANUS_PLUGIN_BRIDGE` names the bridge (ADR 0112). The
  verifier is mutable and each method returns it, so a test configures it in one chain. Nothing is
  sent before `verify()`.
- The maps passed through — `withBroker`, `withUrls`, `withOptions` — are the protocol's documents,
  keyed as it spells them (`"consumer-version-selectors"`, `"provider-version"`).
- `StateSetup` returns a `Map` of provider-state values, or `null` for none. A handler that cannot
  reach its state throws `StateUnsupportedException` with the reason; any other exception it throws
  is a failed setup. The handlers are functional interfaces that may throw checked exceptions.
- A `RequestFilter` receives a `Map` with a member per request slot, each slot's content as the
  engine sent it, and returns the request; `null` changes nothing.
- A `MessageProducer` receives today's request for the message as a `Map` and returns a `Message`:
  `Message.of(body)`, then `withContentType` and `withMetadata`. The body is a `byte[]`, a `String`,
  or any other value, written as JSON by Jackson. With no content type it is unlabelled, and the
  engine reads its type from the metadata, else its octets.
- `verify()` returns the `VerificationResult` for `verified` and `filtered` runs; a test that must
  not pass a filtered run checks `status()`. Its `warnings()` are the run's `verification/warning`
  payloads, such as a provider state no handler sets up (ADR 0058). The run's report, which the engine
  writes, is printed to standard output as it arrives, as `janus verify` prints it: each interaction,
  its states and its outcome, then the summary (ADR 0059). `withOptions` may give its own `report`,
  such as `Map.of("error-chain", true)`; the SDK lays nothing out itself. Handlers are called on the endpoint's own threads, not
  the test's.
- `start()` starts the same run and returns a `Verifier.VerificationRun`, whose `next()` returns each
  interaction result as the engine reports it, and `null` once the run has ended; `result()` is the
  run's result. Close it, however it ends: that stops the handlers and the engine. `verify()` is
  `start()`, read to the end.

## Provider test-framework integration

- **`JanusProviderExtension`** (ADR 0056 decision 3), registered in a static field with
  `JanusProviderExtension.of(verifier)` or `of(() -> verifier)`, the supplier called when the factory
  runs, so a provider URL chosen in `@BeforeAll` is known. A `@TestFactory` returns
  `janus.interactions(this)`.
- `interactions(this)` declares the instance's `@State` and `@ProvidesMessage` methods on the
  verifier: those of its class, its superclasses and its interfaces' default methods, the most
  specific declaration of a signature winning. A `@State` names states (`value`, several allowed) and
  an `action`, `SETUP` by default. A method takes no parameter or one `Map`, and a setup returns a
  `Map` of values or nothing. A `@ProvidesMessage` method returns a `Message`, bytes, a string, or a
  value written as JSON. Methods may be private and package-private; they are called reflectively, on
  the endpoint's threads, and an exception they throw is the handler's.
- The stream it returns is one run. Each interaction result is a dynamic test named
  `<consumer>: <description>`, with ` [<variant>]` when the variant is not `base`, made when the
  engine reports the result. `verified` passes. A pending failure, or a `skipped` result, is aborted
  (`Assumptions.abort`): reported, failing nothing. Anything else fails, with the result's mismatches
  or error. After the last result, a test named `verification` fails when the run failed with no
  failed result to show it, and is aborted when the run was filtered.
- Closing the stream, which JUnit does, closes the run, and `afterAll` closes any run still open.
- pact-jvm's annotations map to these as
  [`provider-test-migration.md`](../../Documentation/provider-test-migration.md) records.
- Under Spock, a feature calls `verify()` on a `Verifier` whose states are closures, and checks the
  result's `status()`; a failed run throws `VerificationFailedException`, naming each failure. The run
  is one feature, not one per interaction.

## Recording a provider shape

- `ShapeRecorder.forProvider(provider)`, then `withShapeDir`, `withEvidenceDir`, `withSource`,
  `withPolicy` and `withEmbedding`, each returning the recorder, then `observe(operation, response)` or
  `observe(operation, response, options)` per answer, then `finish()`, which returns the path the engine
  wrote, or null when nothing was observed (behavioural spec 'shape-recorder', 'observe',
  'finish-recording'; ADR 0086). A test class makes one in a `static` field or `@BeforeAll` and calls
  `finish()` in `@AfterAll`; a Spock specification makes it `@Shared` and finishes it in `cleanupSpec`.
- `operation` is a `Map` written as a request's slots are: `Map.of("method", "GET", "path",
  Shapes.pathTemplate("/orders/{id}"))`. `path-template` is `Shapes.pathTemplate(template)` and
  `Shapes.pathTemplate(template, example)`.
- `response` is a `ShapeRecorder.Response`: `new Response(status, headers, body)`, each header's field
  lines and the body's octets, or `Response.of(httpResponse)` for a `java.net.http`
  `HttpResponse<byte[]>`, which carries the request it answered, so its method and path are sent as
  the `request` part. `ShapeRecorder.Options.none()` and its `withDescription`, `withStates` and
  `withRequest` copies are the options bag.
- Defaults: the shape directory is `shapes`; the evidence directory is `target/janus/evidence` in a
  directory with a `pom.xml` and `build/janus/evidence` otherwise, each under the working directory, so
  `mvn clean` or `gradle clean` clears stale counts. The source is the name of the class that called
  `forProvider`, found with `StackWalker`, so no test framework is involved.
- `observeMessage(operation, message, options)` records a message the provider produced, on the same
  recorder (behavioural spec 'observe-message'; ADR 0090). `operation` is a `Map` of `metadata`, itself
  a `Map` of name to template, and `body`: `Map.of("metadata", Map.of("queue", "orders.placed"))`.
  `message` is the `Message` a `@ProvidesMessage` method returns, so a test can record what its producer
  returns. The options bag is `ShapeRecorder.MessageOptions.described(description)`, the description
  being required, and its `withStates` and `withRequest(message)` copies; null options are refused, as
  a missing description is.
- `observe` and `observeMessage` return the engine's answer as a `Map`, `warnings` included. A refused
  call throws `IllegalArgumentException`; an engine error `JanusEngineException`.

## Logging

- The engine's logs are the JVM's own (ADR 0061): its events go to the SLF4J logger
  `io.pact.janus.engine`, each at its own level, as `target: message key=value …` (`EngineLog`). The
  engine logs at the most detailed level that logger has enabled, so a project sets it where it sets
  any logger: `logging.level.io.pact.janus.engine=debug` under Spring Boot, or a Logback or Log4j2
  logger entry. A `RUST_LOG` in the environment is passed as it is, and the events it lets through are
  still logged at their own levels.
- The SDK starts the engine with `JANUS_LOG_FORMAT=json` and reads its stderr on a daemon thread,
  reading each event's members, never its text. A line that is not an event (a crash, or the text of
  an engine older than `JANUS_LOG_FORMAT`) goes to the test's stderr as it is.
- With no SLF4J provider on the class path, the engine's stderr is inherited, at `warn` unless
  `RUST_LOG` says otherwise.

## Packaging and distribution

- Coordinates `io.pact.janus:janus-sdk` and `io.pact.janus:janus-bindings`, at the version in
  `gradle.properties`, and `io.pact.janus:janus-facade`, pact-jvm's consumer DSL over the SDK (S2.5b,
  ADR 0070), which only a suite moving from pact-jvm adds. Released as files on a GitHub release tagged `jvm-sdk/v<version>` (ADR 0060):
  each module's jar, sources jar, Ivy descriptor and POM (`./gradlew releaseFiles`). Gradle reads
  them in place through an `ivy` repository; Maven installs them with `install:install-file`.
  `release-check/` is a project outside the SDK that resolves them as a user would, which
  `release-sdks.yml` runs before publishing. Dependencies: `slf4j-api` (the engine's logs, ADR 0061), `jackson-databind` (frames are JSON, and the bindings carry Jackson 2
  annotations) and, `compileOnly`, `junit-jupiter-api` for the extension. Nothing else.
- **The engine is not bundled; it is pinned** (ADR 0060 decision 6). The build copies
  `sdks/engine-release.json` into the jar beside `EngineRelease`, which reads it. The subprocess
  embedding runs the executable `JANUS_ENGINE` names, else that release's engine, from the cache
  (`JANUS_ENGINE_CACHE`, else `pact-janus/engines` in the user's cache directory) or fetched into it
  from the release, or from `JANUS_ENGINE_MIRROR`, and never a file with another digest. It never
  looks on the `PATH`. `JanusOptions.withEmbedding(SubprocessEmbedding.of(path))` names one
  explicitly. When it cannot fetch or start one, an `EngineNotStartedException` (an `IOException`)
  says why (the fetch failed, a path that does not exist, a file that is not executable), then each
  way to get one: a mirror, this platform's release asset, or a build. It carries no stack trace or cause, so a report
  shows the message alone, wrapped to `COLUMNS` when that is set. The SDK's own build runs `cargo build -p pact_janus_cli --bin janus-engine` before its
  tests (Gradle task `:sdk:buildEngine`) and points `JANUS_ENGINE` at the result, so tests never run
  against a stale engine.
- **Embedding.** Subprocess only, which ADR 0023 makes every SDK's primary: a WASM guest cannot host
  a consumer test's mock server (Phase 9 finding 3), so Chicory, the superseded ADR 0003's choice, is not. `Embedding`/`FramePipe` is
  the seam a Chicory embedding would implement: `FramePipe.call(byte[]) -> byte[]` is exactly the
  WASM call pipe's shape (engine-protocol spec §3.1).
- **Protocol version.** Pinned to protocol 1. `engine/hello` offers `[1]` and declares no
  capabilities, so frames are always JSON and events are never pushed.
- **HTTP clients against the mock.** Any HTTP/1.1 client works, including the JDK's
  `HttpClient.newHttpClient()`: the mock declines its HTTP/2 cleartext upgrade offer and answers
  over HTTP/1.1. (It did not answer at all until the fix following the 6.3 report.)

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| `boolean` | spelled `bool(example)` | `boolean` is a reserved word in Java; no other spelling reads as the primitive |
| `literal`, `one-of`, `given`, `request` (headers/query maps) | a `Map` with no defined encounter order (`Map.of`, `HashMap`, …) is written in **key order**, not "the order written"; a `LinkedHashMap`, a `SortedMap`, or `Shapes.map(...)` keeps its own order | Java has no ordered map literal. `Map.of` discards the written order, and its iteration order is salted per JVM run, so honouring it would make the same DSL produce different documents run to run. Key order is the only deterministic choice left. It only changes member order, never content. (The contract's canonical writer keys open maps — parts, shapes' members, params — in sorted order anyway, for deterministic bytes.) |
| `each-like` | the options bag is a `Cardinality` value: `Cardinality.min(1)`, `.max(5)`, `.between(1, 5)`, or no argument | a Java method cannot take `{ min: 1 }`; `Cardinality` carries "given" vs "not given" so absent bounds are still not written |
| `regex` | also accepts a `java.util.regex.Pattern`, and refuses one compiled with flags its text does not carry | the spec requires refusing out-of-band options; `Pattern.flags()` folds inline flags in, so the SDK compares against the flags the bare pattern text compiles to |
| `any-of` | `anyOf(null)` (a null varargs array) means one option, `null` | Java passes a lone `null` argument as a null array; that is what the author meant |
| `request`, `response` | a header or query value may also be any `Number` that is a whole number within ±(2^53 − 1) — including a `double` like `3.0` — or a `Boolean`, written as the one string that spells it | no longer a deviation: ADR 0019 made this the rule for every SDK, and the entry stays only to name what Java accepts. A `float`/`double` with a fractional part, a `long` past the bound, an `Instant`, `null` and everything else are refused at the call |
| `execute` | also offered as `JanusExtension.variants(...)` for a `@TestFactory`, where each variant fails as its own test instead of `execute` failing once | the style skeleton asks for per-variant test results. The protocol sequence and the `finalise` verdict are identical |
| `janus` | an engine that *agrees* a protocol version other than 1 fails the first `execute` with `JanusEmbeddingException`, not an engine error | the spec says "fails with the engine's error", but in that case the engine sent none. The protocol has no code for it |
