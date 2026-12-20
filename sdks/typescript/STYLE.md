# TypeScript SDK style guide

This SDK's copy of the [style-guide skeleton](../../Documentation/specs/sdk-specification/examples/style-guide-skeleton.md)
(SDK spec §5). It records how the [behavioural specification](../../Documentation/specs/sdk-specification/behavioural-spec.json)
is *expressed* in TypeScript — never a different semantics. Where this file and the behavioural
specification disagree, the behavioural specification wins and this file has a bug.

## Naming and module layout

- Primitive ids become camelCase functions and methods: `each-like` → `eachLike`, `any-of` → `anyOf`,
  `one-of` → `oneOf`. `janus` is the `Janus` class (`useJanus` under Jest and Vitest); `interaction`, `execute`
  and `finalise` are its methods; `given`, `request` and `response` are methods of the builder
  `interaction` returns. The `literal` primitive is not a function — it is what happens to a plain
  value written where a shape is expected. `when-variant` and `variant-cases` are `whenVariant` and
  `variantCases`, written as a `given` param's value; `variantCases`' default is a trailing optional
  argument, so "no default" and "a default of `undefined`" cannot be confused.
- `exclude` is a method of both builders, `.exclude(when, reason)`, its `when` a list of
  `[dimension, point]` tuples (`ExcludedPoints`): `.exclude([["status", "SHIPPED"], ["shippedAt",
  "absent"]], "the service dates a shipped order")`. A tuple keeps the pairs in the order written, which
  an object keyed by dimension would too, but it would also let one exclusion name a dimension once
  only, a limit the specification does not set. The reason is a required argument; whether it is blank
  is the engine's to say.
- `message` is `Janus.message`, returning a `MessageBuilder` (ADR 0068): `given` as an interaction's,
  and `message-contents` and `message-request` spelled `contents` and `request` on it, each an options
  bag of `metadata` and `body`. The builder has no `response`, and an `InteractionBuilder` no
  `contents`, so a chain mixing HTTP and a message does not type-check. `execute` is overloaded: a
  `MessageBuilder` takes a `MessageClosure`, `(message, variant)`, whose `message` is a
  `ReceivedMessage` — `body` a `Uint8Array`, `contentType` (`undefined` for none), `metadata`, and
  `text()` and `json()` reading the body; a synchronous message's `request` is one more
  `ReceivedMessage`.
- A primitive whose `signature` is empty is still a function, called with no arguments —
  `forbidden()`, not a `forbidden` constant. Every shape helper is then written the same way, and a
  call is a fresh node rather than one document fragment shared by every use of it.
- Layout, by SDK layer (SDK spec §2):
  - `src/generated/` — layer 1, the generated bindings (task 6.1). Never edited, never linted.
  - `src/engine/` — the embedding: `pipe.ts` (the frozen frame pipe), `subprocess.ts` (the
    `janus-engine` embedding), `engine.ts` (typed operations over the pipe).
  - `src/shapes.ts`, `src/interaction.ts`, `src/message.ts`, `src/janus.ts`, `src/verifier.ts`,
    `src/recorder.ts`, `src/errors.ts` — the idiomatic layer.
  - `src/jest.ts` and `src/vitest.ts` — the test-framework integrations, separate entry points
    (`pact-janus/jest`, `pact-janus/vitest`) so the core never imports a test framework.
- Generated types are used inside the idiomatic layer and appear in its public types where the
  protocol's own document *is* the answer (`Variant` is `protocol.VariantDescriptor`; `build()`
  returns `contract.InteractionSpec`). Users import from `pact-janus`, not from `generated/`;
  `pact-janus/bindings` exists for hosts that speak the protocol directly.

## The async model

- Every operation that reaches the engine returns a `Promise`. Building an interaction is synchronous:
  it makes no call.
- The `execute` closure may be sync or async; it is awaited per variant, so variants never overlap. A
  thrown error or rejected promise fails that variant, is collected, and does not stop the remaining
  variants; `execute` then rejects once with every failure.
- One `Janus` object serves one suite, sequentially. Two `execute` calls in flight on one object at
  once are not supported: the engine's mock arms one variant at a time per transport (plan task 4.5's
  exchange loop), so concurrent tests would serve each other's variants. Vitest runs a file's tests
  sequentially by default; `test.concurrent` must not be used with a shared `Janus`.

## The contract file

- The engine writes it (ADR 0065). `finalise` sends `write`: `<contractDir>/<consumer>-<provider>.janus.json`,
  resolved against the working directory, and `merge`, or `overwrite` when `overwriteContract` is set.
  It resolves with the path the engine answered, as `contractFile`. The SDK opens no file.
- Several test files recording one consumer and provider, which Jest and Vitest run in workers of
  their own, each with an engine of its own, merge into that one file. An interaction two of them
  recorded differently fails the second to finalise with the engine's `contract-conflict`, a
  `JanusError` naming it, and the file keeps the first's.
- What merges is whatever the file held, an earlier run's included: clear `contractDir` before a run,
  as pact-js users clear their pact directory.

## The error surface

| Failure | Type | What it carries |
|---|---|---|
| any engine error frame (engine-protocol spec §10) | `JanusError` | `code`, `category` (absent → `internal`), `details` and `problems` verbatim; the message leads with the interaction's description and lists each problem's `pointer` |
| one or more variants the engine did not verify | `VariantsFailedError` | `failures[]`: each variant descriptor, the `result` the engine answered its report with (ADR 0064), and the closure's `cause` when it threw; the message names each by label and id |
| no contract written | `ContractWithheldError` | the engine's `results` and `refused`, and `interactions` — the descriptions of those that did not verify, then of those the engine refused |
| no engine to start | `EngineNotStartedError` | why, then each way to get one: this platform's release asset, or a build. Wrapped to the terminal when there is one, never inside a URL or a command, and with no stack or cause, so a test runner prints the message alone |
| the engine process died | `Error` | what the pipe saw; this is not an engine outcome |
| a provider run whose status is `failed` | `VerificationFailedError` | `result` (status, summary, results, warnings) and `failures`: the failed results that are not pending |
| a verifier naming no source, or two | `TypeError` | thrown by `verify` before anything is sent |

One `JanusError` class, not one per code: codes are an open vocabulary (engine-protocol spec §2.2), so
a subclass per code would be a closed set pretending to be open. `details` stays a plain record for
the same reason; `problems` is the one member promoted to a typed accessor, because two primitives'
`errors` entries name it.

## Builder ergonomics

- A fluent chain, as in the RFC: `janus.interaction(d).given(...).request({...}).response({...})`.
  `request`/`response` take an options bag with the slot names as keys.
- A shape helper returns an instance of the `Shape` class; `compile` recognises helpers by
  `instanceof Shape`, so a plain object literal with a `shape` member is still a plain object
  (behavioural spec `literal`).
- Bare values follow the `literal` rule exactly; headers and query follow `request`'s name-to-list
  rule: `headers: { Accept: 'application/json' }` means `accept` with the one value
  `application/json`. A value may be a string, a whole number (`{ 'X-Count': 3 }` sends
  `X-Count: 3`), a boolean, a list of those, or a shape helper; `MultiValue` is that type, and
  anything else — a fractional number, a `Date`, `null` — is refused at the call, as are two names
  that collide once lower-cased (ADR 0019). Note that this is an exact comparison — see
  [Phase 9 finding 1](../../Documentation/prototype/phase-9-findings.md) for why a provider adding
  `; charset=utf-8` to a *response* header will fail it today.
- `content(mediaType, document)` returns a `Content`, not a `Shape`: it names a whole slot, so it is
  its own class, and `RequestParts.body`/`ResponseParts.body` are the only members typed to accept
  one (`Template | Content`). Anywhere else the type checker refuses it, and `compile` refuses it at
  run time for a caller that cast around the types (behavioural spec `content`, ADR 0019).
- **A multipart body** is `content` with the multipart component's document: an object of part names,
  each an array of parts, each part its `headers` (names lower-case), `filename` and `body` (ADR 0040).
  A part's `body` is read by its own `content-type` header. A mock or a test's message is written at the
  boundary the type names; an arrival is split at the boundary its label names (ADR 0133), so a
  consumer whose parser needs one boundary pins it, here on the message's `contentType`. A producer
  returns the octets labelled with their type, boundary included. `live/multipart-message` is this case.

  ```ts
  const bundle = janus.message("a test case bundle").contents({
    metadata: { contentType: "multipart/form-data; boundary=BUNDLE" },
    body: content("multipart/form-data; boundary=BUNDLE", {
      testcase: [{ headers: { "content-type": "text/plain" }, filename: "cases.yaml", body: regex(/marker:\s*v1/, "marker: v1") }],
    }),
  });
  // The provider's test:
  verifier.message("a test case bundle", () => ({ body: bundleOctets, contentType: "multipart/form-data; boundary=BUNDLE" }));
  ```
- `headerList(...elements)` returns a `HeaderList`, for the same reason: it describes a header's field
  lines, so `RequestParts.headers` and `ResponseParts.headers` are the only members typed to accept one
  (`HeaderValue`, which is `MultiValue | HeaderList`). Its elements are rest parameters, as `anyOf`'s
  options are, each spelled by the header-value rule. A query value or anything `compile` reads
  refuses it at run time (behavioural spec `header-list`, ADR 0082). A plain list keeps meaning
  several field lines.
- `generated(of, generator, config?)` returns a `Shape`: the node `of` compiles to, copied, with its
  `generator` (behavioural spec `generated`, ADR 0085). The generator's name is a string, as the
  component spells it (`"pact:Uuid"`), and `config` a plain object, written as given; the SDK has no
  helper per generator. `of` is typed `Template`, as every nested shape is, so a structural helper's
  result or a map type-checks and is refused at run time with a `TypeError` saying which operator it
  was, suggesting `optional(generated(...))` for an `optional` or `nullable`.
- Components are the `components` member of `JanusConfig`, a list of `ComponentDeclaration`s — the
  project configuration's own document, typed loosely because its vocabulary is open. The SDK does
  not read `consumer.janus.yaml`: a YAML parser would be the SDK's first runtime dependency, and the
  behavioural specification asks only for the declarations (third-party component report §4).

## Test-framework integration

- Jest and Vitest: `useJanus(config)` at the top of a test file (or `describe`), imported from
  `pact-janus/jest` or `pact-janus/vitest`, creates the suite's `Janus` and registers
  `afterAll(() => janus.finalise())`, so the session is released and the contract written after the
  last test, pass or fail — and a withheld contract fails the suite. Jest reports it as the test
  file's "Test suite failed to run", and Vitest as the file's error.
- A variant that fails throws from `execute`, so it fails the test that ran it in either framework,
  and the file's other tests are unaffected.
- **Each variant a test of its own** (staged plan S3.5): `await janus.variants(interaction, closure)`
  on the `Janus` `useJanus` returns registers one test per variant the engine selects, named
  `label [id]` (`base` for the base variant), with the framework's own `test`. A failing variant fails
  only its own test, with its closure's error, or the engine's verdict when the closure passed and the
  engine did not verify the variant, and the engine withholds the contract. The engine selects the
  variants, so they are known only after an `await`: Vitest takes it at the top level of a test file or
  inside an async `describe`, and Jest at the top level of an ES module test file. Jest from CommonJS
  cannot register a test after an `await`, and has `execute` alone. `variantTests` on any `Janus` answers
  the same tests as `{ name, run }`, for another framework that registers tests that late.
- **What the mock made of each request is logged while the test runs** (behavioural spec 'execute',
  engine-protocol spec §9.6): `pact-janus: 'get an order' [shippedAt=absent [response.body…]]: the
  request did not match`, then each mismatch, through `console.warn`, so Vitest and Jest show it under
  the test that ran it; a request that matched through `console.debug`. The test's `logLevel`, else
  `LOG_LEVEL`, else `warn`, decides which are shown, as it decides the engine's.
- `pact-janus/jest` takes `afterAll` from `@jest/globals`, which Jest's runtime provides to every
  module it loads, so it works with `injectGlobals: false` and needs no package installed beside
  Jest. It is CommonJS and ES modules alike; Jest runs ES module test files only under Node's
  `--experimental-vm-modules`, as it does any ES module.
- `pact-janus/vitest` is ES modules only. Vitest refuses to be `require()`d, so a Vitest test file
  imports, even in a CommonJS project.
- With another framework, use `new Janus(config)` and call `await janus.finalise()` yourself, in
  whatever after-all hook the framework has.
- The provider side imports no framework (`Verifier`, `pact-janus/verifier`), so it runs under Jest
  and Vitest alike.
- The conformance suite's framework cases hold each integration to this (ADR 0078): a consumer suite,
  a suite whose contract is withheld, and a provider test, each a test file Jest runs from CommonJS
  and as ES modules, and Vitest runs, in a project the built package is installed in as a user
  installs it (`conformance/cases/framework/`). `test/frameworks.test.ts` runs what one file cannot
  show: Vitest files in workers of their own merging into one contract, and pact-js's verifier under
  Jest.
- `engine: { command }` names the `janus-engine` executable, else `JANUS_ENGINE` does, else the SDK
  runs the engine it was released with, fetched on first use, as the JVM SDK does.

## Logging

- As pact-js: the `logLevel` option of `Janus` and `Verifier` (and of `pact-janus/verifier`), else
  `LOG_LEVEL`, else `warn`, so a request the mock could not match is logged and start-up chatter is
  not (ADR 0061). Spelled as pact-js spells it, in any case: `trace`, `debug`, `info`, `warn`,
  `error`; `fatal` is `error`, and `silent` and `none` are `off`. An unknown level fails the call
  that would start the engine, naming where it came from. It becomes the engine's `RUST_LOG`
  (`src/engine/release.ts`'s `engineEnvironment`), unless `RUST_LOG` is set, which is passed as it
  is.
- The engine's stderr is inherited, so its logs are printed where Node prints a child's output.

## Provider verification

- `new Verifier({ providerUrl, pacts | broker | urls, options?, transport?, config?, components?, pluginBridge?, engine? })`,
  then `.state(name, setup | { setup, teardown })`, `.requestFilter(filter, { changes? })` and
  `.message(description, produce)`, each returning the verifier, then `await verifier.verify()`
  (ADR 0055, ADR 0056). Nothing is sent before `verify`. `transport` is the HTTP transport's options
  beside `base-url` (`headers`, `client`), passed as given. `pluginBridge` is the path of
  `janus-plugin-bridge`; without it, `JANUS_PLUGIN_BRIDGE` names the bridge (ADR 0112).
- The SDK's own options are camelCase; the documents it passes through — `broker`, `urls`,
  `options` — are spelled as the protocol spells them (`"consumer-version-selectors"`,
  `"provider-version"`), because they are the protocol's documents and the SDK translates none of
  them.
- A state's `setup` returns an object of provider-state values, or nothing. A handler that cannot
  reach its state throws `StateUnsupportedError` with the reason; anything else it throws is a
  failed setup.
- A request filter receives `{ method, path, query, headers, … }`, each slot's content as the engine
  sent it (headers as lists of values), and returns the request; returning nothing changes nothing.
- A message producer receives today's request for the message (`{ description, providerStates,
  request? }`) and returns `{ body, contentType?, metadata? }`. The body is a `Uint8Array`, a string,
  or any other value, written as JSON. With no `contentType` it is unlabelled, and the engine reads
  its type from the metadata, else its octets.
- `verify` resolves with the result for `verified` and `filtered` runs: a test that must not pass a
  filtered run checks `result.status`. It rejects with `VerificationFailedError` for `failed`.

## Recording a provider shape

- `new ShapeRecorder({ provider, shapeDir?, evidenceDir?, source?, policy?, engine?, logLevel? })`,
  then `await recorder.observe(operation, response, { description?, states?, request? })` per answer,
  then `await recorder.finish()`, which resolves with the path the engine wrote (behavioural spec
  'shape-recorder', 'observe', 'finish-recording'; ADR 0086). Under Jest or Vitest,
  `useShapeRecorder(config)` from `pact-janus/jest` or `pact-janus/vitest`, called at a test file's
  top level, names the file as the source and finishes after its tests, as `useJanus` finalises.
- `operation` is written as a request's slots are: `{ method: "GET", path: pathTemplate("/orders/{id}") }`.
  `path-template` is `pathTemplate(template, example?)`, a shape helper like any other.
- `response` is a `fetch` `Response`, read from a clone, so it is handed over before its body is read,
  or `{ status, headers?, body? }`: each header a string or its field lines, the body a `Uint8Array` or
  a string, written as UTF-8. A `Response` carries no method, so `request` is the option's alone.
- Defaults: `shapeDir` is `shapes` and `evidenceDir` `.janus/evidence`, both under the working
  directory; `.janus` is a directory a project ignores, as it ignores `node_modules`. `source` is the
  test file relative to the working directory, written with `/`: `useShapeRecorder`'s, or the one
  Jest's global `expect` names. With none, `finish` throws a `TypeError` naming `source`.
- `await recorder.observeMessage(operation, message, { description, states?, request? })` records a
  message the provider produced, on the same recorder (behavioural spec 'observe-message'; ADR 0090).
  `operation` is `{ metadata?, body? }`, written as `message-contents`' slots are:
  `{ metadata: { queue: "orders.placed" } }`. `message`, and `request` for a synchronous message, are
  `pact-janus/verifier`'s `Message`, `{ body, contentType?, metadata? }`, as a message producer returns
  one, so a test can record what its producer returns. `description` is required.
- `observe` and `observeMessage` resolve with the engine's answer, `{ observations, interactions,
  warnings? }`. A refused call throws a `TypeError`; an engine error a `JanusError`.

## pact-js's provider API (`pact-janus/verifier`)

- `Verifier`, `MessageProviderPact` and `providerWithMetadata`, taking pact-js's options by pact-js's
  names (ADR 0056 decision 4). Each option becomes the protocol member S1.13 maps today's CLI option
  to; [`provider-test-migration.md`](../../Documentation/provider-test-migration.md) has the table.
- It is `src/facade/`, the thinness audit's `facade` layer, with a budget of its own: the one place
  in this SDK that spells someone else's API, so the one most likely to grow logic.
- An option with no Janus meaning that would change a run is refused by name with a `TypeError`
  before an engine starts (`beforeEach`, `providerStatesSetupUrl`, …). One that only tuned pact-js's
  proxy or logs is accepted and does nothing.
- It imports no test framework, so it runs under Jest and Vitest alike, and `require()` loads it as
  `import` does (below), as a pact-js test suite in CommonJS needs.
- `verify` prints the run's report to standard output as it arrives, as pact-js prints the verifier's:
  each interaction, its states and its outcome, then the summary. The engine writes it
  (`options.report`, ADR 0059), so this SDK, like `janus verify`, lays nothing out; `options` may give
  its own `report`, such as `{ "error-chain": true }`.

## pact-js's consumer API (`pact-janus/pact`)

- `Pact` (`PactV4`), `PactV3`, `Matchers` (`MatchersV3`), `XmlBuilder` and `SpecificationVersion`,
  by pact-js's names, beside the provider side's, so a suite moves by changing its import
  ([ADR 0066](../../Documentation/decisions/0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md);
  [`consumer-test-migration.md`](../../Documentation/consumer-test-migration.md) has the verdicts).
- The matchers return pact-js's own data, the FFI's integration JSON, unchanged. The builders record
  the `pact_ffi` calls pact-js's would make, in its order, and `executeTest` hands them to
  `consumer-session/add-pact-interaction`. Neither decides what a value admits: the engine converts
  the interaction as `janus upgrade` converts a pact.
- Each `executeTest` starts an engine, one session, adds the interaction, serves its one variant,
  runs the test, reports its verdict, and finalises, writing `<dir>/<consumer>-<provider>.janus.json`
  by merge. It fails as pact-js's does: the test's own error, else "Test failed for the following
  reasons" naming each mismatch or missing request.
- What the engine cannot carry is refused by name at the call (`usingPlugin`, `tls`, the message
  API until S2.5c); what only decorated a pact file (`pending`, `comment`, …) is accepted and does
  nothing. A `lossy` conversion finding is printed with `console.warn`, prefixed `pact-janus:`.
- It is `src/facade/`, the `facade` layer, as the provider side is. Its budget is most of the layer's:
  pact-js's builder surface is wide, though no method holds more than recording a call.

## Packaging and distribution

- npm, Node ≥ 22.6 (the generator script uses type stripping). The `pact-janus` package is
  `private: true`: it is released as a tarball on a GitHub release (below), not published to npm.
- ES modules, and a CommonJS build beside them: `npm run build` writes `dist/` and `dist/cjs/`
  (`tsconfig.cjs.json`), and each export gives `require` the second. pact-js is CommonJS, and Jest's
  runtime cannot `require()` an ES module before Node 24.9, so a pact-js suite moving to
  `pact-janus/pact`, `pact-janus/verifier` and `pact-janus/jest` need it. `pact-janus/vitest` is ES modules only, as
  Vitest is. A process that loads the SDK both ways has two copies of its classes, so `instanceof` across them fails.
- The engine is not bundled; it is pinned (ADR 0060 decision 6). `src/engine/pin.ts` names a
  `janus-engine` release by version and by digest per platform: `sdks/engine-release.json`, which
  `engine-pin` writes there too. Told no executable, the SDK runs that release's engine, from the
  cache (`JANUS_ENGINE_CACHE`, else `pact-janus/engines` in the user's cache directory) or fetched
  into it from the release, or from `JANUS_ENGINE_MIRROR`, and never runs a file with another digest
  (`src/engine/release.ts`). It never looks on the `PATH`. When it cannot fetch or start one, an
  `EngineNotStartedError` says why (the fetch failed, a path that does not exist, a file that is not
  executable) and each way to get one: a mirror, this platform's release asset, or a build.
- Released as `pact-janus-<version>.tgz` on a GitHub release tagged `typescript-sdk/v<version>`, and
  installed by its URL (ADR 0060); `package.json` stays `private`, so it is never published to npm by
  mistake. `release-check/` is a project outside the SDK that installs the packed tarball and uses
  it, which `release-sdks.yml` runs before publishing.
- The protocol version this SDK speaks is fixed at 1 (`engine/engine.ts`) and offered in `engine/hello`.

## Deviations from the behavioural specification

| Primitive | Deviation | Reason |
|---|---|---|
| `execute` | Within one test, each selected variant is a line in `execute`'s failure, not a separately reported test; `variants` makes each a test of its own where the framework allows (above) | Vitest and Jest cannot add tests to a test that is already running. `variants` registers them before any test runs, once the engine has selected them, which Jest from CommonJS cannot. The failure message names every failed variant by label and id, which task 4.6 found is what makes a failing variant identifiable (SDK spec §5 SHOULD). |
