# AGENTS.md

Guidance for AI coding agents working in this repository: Claude Code, which reads it through
`CLAUDE.md`'s import, GitHub Copilot (the coding agent and PR review), and any other agent that reads
`AGENTS.md`. It is the only copy, so edit it here.

## Overview

Pact Janus is a ground-up redesign of the [Pact](https://pact.io) contract testing framework, based on
the [Pact MkII RFC](https://github.com/pact-foundation/roadmap/pull/146). It began as a prototype of
the RFC and is now the real build, hardening that prototype in place (ADR 0027): a single
Rust reference engine behind a coarse-grained versioned protocol, thin language SDKs, declarative
interaction specs compiled to inspectable matching plans, a shape language with variant testing, and
plugins as first-class components.

Three sources are the source of truth and take precedence over this file when they conflict:

- `Documentation/staged-implementation-plan.md` — the plan for the real build, and the live one;
  item ids like "S1.4" refer to it. `Documentation/prototype/project-plan.md` — the phased plan the
  prototype was built to; task numbers like "1.6" or "G1" refer to it. It is finished, and it and the
  reports beside it are a record: cite them, do not update them.
- `Documentation/decisions/` — ADRs. Every gate and contested design choice lands here. Do not
  re-litigate an accepted ADR in code; propose a superseding ADR instead.
- `Documentation/specs/` — the Phase 2 design specifications. Normative for the code that
  implements them; the schemas they ship are the specified surface, not documentation of it.
  `engine-protocol/` (task 2.1) governs every frame crossing the engine boundary;
  `shape-language/` (task 2.2) governs shapes — what they admit, how they compose, and the
  variant dimensions they contribute; `variant-semantics/` (task 2.3) governs variants — which
  ones get selected, how they are named and recorded, and how they drive provider state;
  `plan-grammar/` (task 2.4) governs plans — the node grammar, the action set, the text forms
  `explain` prints, and the golden-corpus format; `contract-file/` (task 2.5) governs the Janus
  contract — the recorded artifact's identity, its interaction record, how shapes and exercised
  variants are written down, and v1–v4 pact conversion. It is **not** a "pact v5" (ADR 0011);
  `component-interfaces/` (task 2.6) governs the four interfaces the kernel loads behind it —
  transport, content, matcher/generator, hook — the pipe they speak, what a component contributes,
  the three bindings, and how out-of-tree components are distributed, sandboxed and resolved;
  `lifecycle-hooks/` (task 2.7) governs the hook *system* the hook interface sits inside — the point
  vocabulary and each point's context and mutable set, ordering and failure semantics, the
  configuration document the loader resolves before the engine sees it (ADR 0014), the four
  implementations, and the scripted-hook runtime and its API (ADR 0015);
  `subsumption-check/` (task 2.8) governs the `admits(provider) ⊆ admits(consumer)` walk — the
  composition rules on top of the shape language's own comparability classes, the provider-shape
  artifact, the finding vocabulary and report format, and the warn/block policy with exemption
  scoping (ADR 0016); `sdk-specification/` (task 2.9) governs what a Janus SDK is — the canonical,
  language-independent behavioural spec every idiomatic layer implements, the per-language
  style-guide skeleton, the compatibility-facade classification for today's DSL, and what
  "conformant" means (ADR 0017).

> **Status**: the prototype is complete — Phases 0–9 of the project plan are done, and the staged plan
> for the real build is `Documentation/staged-implementation-plan.md` (task 9.4). Since 2026-10-11 that
> plan is the live one: work happens against its item ids (`S0.1`, `S1.4`, …), starting with stage 0a.
> Done so far: S0.12, S0.1 (the plan grammar is v1: every action is `namespace:name`), S0.13, S0.2, S0.3,
> S0.4 (v0.1.0 is released; a change that ships carries a change file), S0.10 (both SDK suites
> run with no Rust toolchain, against a released engine they resolve by its pinned digest), S0.11
> (a release carries `janus-sdk-gates` and `janus-spec.tar.gz`, so one SDK runs its gates from them alone),
> S0.5 (the codename is rename-ready: `Documentation/codename.md`, rehearsed weekly). Stage 0a is done.
> In stage 1a: S1.1 (the differential harness runs in CI, and every verdict `janus verify` and today's
> verifier disagree on is in `corpora/verifier/disagreements.json` with the item that closes it), and
> S1.18 (a v1–v4 regex matches the whole value: the legacy compiler and `janus upgrade` anchor it),
> and S1.2 (ADR 0032: the broker client is a native host capability behind `verification/verify`'s
> `broker` source and `publish` option and `broker/publish-contracts`; specified, built in S1.3),
> and S1.3 (`janus verify` fetches from a Pact Broker, with pending and WIP pacts, and publishes each
> pact's result; `janus publish` publishes contracts; tested against the pinned broker, and weekly
> against the latest), and S1.4 (ADR 0034: a v1–v4 pact's request generators are applied before
> sending, through the built-in `pact` generator component, and a state-change reply's values reach
> its `ProviderState` generators; contracts are S1.19), and S1.5 (ADR 0035: providers and brokers
> are reached through one async, thread-free HTTP client, `engine/http-client`, configured by the
> HTTP client options; `janus verify` takes today's transport options and TLS, proxy and HTTP/2 ones,
> and `Documentation/verifier-migration.md` maps each), and S1.11 (the v1–v4 compatibility layer is
> `engine/kernel/src/legacy/`, the kernel's one HTTP- and JSON-shaped module, and a test holds the rest
> of the kernel to it), and S1.6 (ADR 0036: text bodies decode through the built-in `text` component,
> a body no component claims is bytes, and a v1–v4 text or binary body verifies as today's verifier
> compares it), and S1.20 (ADR 0037: an object's members keep the order they arrived in and nothing is
> decided by it, so a mock serves them as declared; the legacy compiler compiles a body as a document),
> and S1.21 (ADR 0038: form bodies decode through the built-in `form` component, a v1–v4 form body verifies
> as a query string, and its request generators are applied), and S1.22 (ADR 0039: XML bodies decode
> through the built-in `xml` component into a document keyed by element name, a v1–v4 XML body verifies as
> today's verifier compares it, and the legacy harness runs every pact-specification case, skipping none),
> and S1.23 (ADR 0040: multipart bodies decode through the built-in `multipart` component into a document
> keyed by part name, each part's body through the built-in component for its type, and a v1–v4 multipart
> body verifies as today's verifier compares it, so no body kind is refused), and S1.17 (ADR 0041: a
> `--variant` naming an id no document records is refused, and a run that left a variant out reports
> `filtered`, never `verified`, and is not published), and S1.24 (ADR 0042: a v1–v4 body's `values`,
> `eachKey`, `eachValue` and `arrayContains` rules compile as today's verifier applies them), and S1.26
> (ADR 0043: a pact's `Content-Type` is checked once, on the header; today's second check before the
> body is a deliberate difference), and S1.9 (ADR 0044: an `http` hook sends through `engine/http-client`
> with a `client` member and tries a state call three times; hook secrets never reach a log; `exec`
> deadlines end the process group and scripts' memory and stack are bounded), and S1.8 (ADR 0045: a
> v1–v4 interaction that needs a pact plugin is refused by name before anything runs, and the rest of
> its pact verifies), and S1.7 (ADR 0046: a v1–v4 message is asked of the provider through a
> `produce-message` hook; unless one is configured, `janus verify` adds one that asks as today's verifier
> does, routed by `--transports`; a transport names its own parts and rejects a request that does not
> match), and S1.25 (ADR 0047: `janus upgrade` converts text, binary, form, XML and multipart bodies
> into their components' documents, declaring the type a component reads; a pact that names no
> `Content-Type` header has its reply-type check written as a pattern on the header; every v1–v4
> corpus case reaches one verdict compiled directly and upgraded), and S1.19 (ADR 0048: a shape's
> `generator` is `{name, config}`, which `janus upgrade` writes for a v1–v4 generator; a verifier fills a
> contract's request with fresh values after state setup, and a mock its reply on every exchange, while
> the example stays the evidence; S1.1's harness also verifies every fixture's upgraded contract,
> against `corpora/verifier/upgrade-disagreements.json`), and S1.10 (ADR 0049: `match:content-type`
> asks the session's content registry, reading a whole slot from the arrival itself: its declared or
> labelled type, else what its octets are detected as; a v1–v4 `contentType` matcher sniffs the octets),
> and S1.12 (ADR 0050: `verification/explain` takes `components` and `values`, compiling what a run
> compiles and running captured values in the engine; `janus explain --config` and `--executed` use them),
> and S1.28 (ADR 0051: a contract has no pending interactions, pending being the broker's to decide;
> `janus upgrade` converts one without its flag, or leaves it out with `--exclude-pending`), and S1.27
> (ADR 0052: a component's registry credential is its declaration's `source.auth`, interpolated by the
> loader and never repeated; a run reads no environment for it, and only `janus component push|pull`
> read `JANUS_OCI_USERNAME`/`JANUS_OCI_PASSWORD`). S1.13 is built (ADR 0053: `janus verify` takes
> today's spellings and variables where they mean what they did, its filters as `options.filter`,
> pacts by URL as a `urls` source, and `--exit-on-first-error` as `stop-on-first-failure`;
> `Documentation/verifier-migration.md` has a row for every option), and its exit waits on pilot
> providers accepting the dropped rows. S1.29, the CLI output review, is done: an engine error's
> `details` are not printed in text, a component's failure leads with its own code, a hook's failure
> is printed once under the result it failed, a run the engine ends before it verifies anything
> exits 2, and a stopped or aborted run's summary counts `variants.not-run`. So is S1.30: every
> mismatch path is absolute (an element a `for-each` was on, not `~>.value`), and the executed form
> writes an absent value as `ABSENT`. S1.31 coloured the rest of the CLI's output on a terminal, from
> one palette (`cli/src/style.rs`), and stripped it everywhere else. S1.32: `janus explain
> --description` chooses an interaction by its description, listing the candidates when it names
> several or none. S1.33 (ADR 0054): an error carries its causes as `chain`, its layers outermost
> first; the CLI leads with what failed and its root cause, and `--error-chain` prints every layer.
> S1.34 (ADR 0054): a host that declares the `segments` capability gets `text-segments` and
> `message-segments` beside the engine's display text; the CLI colours plans, the `check` page and
> mismatch messages from them, and parses none of it.
> Stage 1a's items are all built; its exit waits on pilot providers. Stage 1b has started: S1.14
> (ADR 0055): an SDK verifies a provider in a test through one `verification/verify`, with state
> handlers and request filters as loopback `http` hooks it serves for the run behind a bearer token,
> and reads `verifier.janus.yaml` through the engine's host (`config/load`, behind `config-loading`).
> Both SDKs have a `Verifier`, and the conformance suite has a `provider` category. S1.15 (ADR 0056):
> message producers are loopback `produce-message` hooks; the JVM SDK has `JanusProviderExtension`
> (`@State`, `@ProvidesMessage`, one dynamic test per interaction result of one run), and the
> TypeScript SDK `pact-janus/verifier`, pact-js's provider API over its own (the thinness audit's
> `facade` layer). pact-js's and pact-jvm's provider examples run on them, their pacts S1.1 fixtures
> under `corpora/verifier/examples/`; `Documentation/provider-test-migration.md` is the migration
> note. They found S1.35, the v4 `statusCode` matcher, now done (ADR 0057): the built-in HTTP component
> runs `http:status-class` as a matcher the embedding registers (now `Engine::register_component`), and the
> legacy compiler compiles a pact's rule to it. ADR 0058: a provider state no `state-setup` hook
> admits is a `state-unhandled` warning, or fails the interaction with `options.unhandled-states:
> fail` (`janus verify --unhandled-states fail`); the SDKs carry warnings on the result. ADR 0059: the
> engine writes a run's report (`options.report`, `verification/report` events); `janus verify` and
> both SDKs print it, so a passing provider test says what it verified, as pact-js's does.
> S1.36 (ADR 0060): each SDK is released from here as files on a GitHub release of its own, tagged
> `typescript-sdk/v<version>` or `jvm-sdk/v<version>` by `release-sdks.yml`, with its own change files,
> version and changelog; an installed SDK told no engine fetches the one its pin names.
> S1.37 (ADR 0061): the engine's logs are the runtime's own. `JANUS_LOG_FORMAT=json` writes each event
> as a JSON line; the JVM SDK logs them through SLF4J to `io.pact.janus.engine`, whose level becomes
> `RUST_LOG`, and the TypeScript SDK takes pact-js's `logLevel` or `LOG_LEVEL`. A `RUST_LOG` that is
> set wins.
> Stage 2 has started. S2.1 (ADR 0062, ADR 0063): the kernel starts no thread itself, running its
> background work through the `background` capability its embedding provides (`Threads` natively,
> checked by `engine/kernel/tests/boundary.rs`); the mock is hyper, serving HTTP/1.1 and HTTP/2; and
> a contract crosses the boundary as its text (`contract-text`, engine-protocol spec §8.9), so both
> SDKs write the engine's bytes, contract-file spec §2.4 says how numbers and strings are written
> (`corpora/contracts/`), and the conformance checker fails when two SDKs' live contracts differ by a
> byte. S2.11, merging several test files' contracts, is new. S2.2 (ADR 0064): an SDK reports each
> variant's test verdict through `consumer-session/report-variant`, whose answer is the variant's result,
> so a variant fails in the test that ran it; behind `test-verdicts`, the engine, not the SDK, withholds
> a contract for a failed test, an unreported variant or a refused interaction. S2.3: a variant's
> payload and request plan are built the first time it is armed and shared by every arming after, so
> re-arming a 100 KB request costs microseconds; a generator's fresh values are still filled per reply.
> S2.4 is split by language, without JUnit 4. S2.4a: `pact-janus/jest` is the Jest integration, as
> `pact-janus/vitest` is Vitest's, and `test/frameworks.test.ts` runs a consumer suite, a suite whose
> contract is withheld and a provider test under Jest, from CommonJS and as ES modules, and under
> Vitest, from the built package as a user installs it. S2.4b: Spock 2 needs no integration (a
> `@Shared @AutoCleanup("finalise") Janus` field), and `FrameworksTest` runs the same three suites
> under JUnit 5 and under Spock against the real engine.
> S2.11 (ADR 0065): `finalise`'s `write` has the engine's host write the contract file, merging test
> files' interactions by identity under a file lock (`contract-writing`); one recorded differently is
> `contract-conflict`. Every contract's interactions are written in identity order. The SDKs write no
> file.
> S2.5a (ADR 0066): `pact-janus/pact` is pact-js's consumer API beside its provider one. Its matchers
> are pact-js's own data and its builders record the `pact_ffi` calls pact-js's make, which
> `consumer-session/add-pact-interaction` makes in the engine (`engine/kernel/src/legacy/builder/`,
> ported from `pact_ffi`) and converts as `janus upgrade` converts a pact. pact-js's consumer examples
> run on it, but the message one (S2.5c, on S2.12, which brings S6.2's core into stage 2) and the
> plugin one; `Documentation/consumer-test-migration.md` has each primitive's verdict.
> S2.12 (ADR 0067): a message is an emissive interaction whose `message` part has `metadata` and
> `body` (a synchronous one has a `request` part too). `janus upgrade` converts v3 and v4 messages,
> `janus verify` asks for a contract's message through `produce-message` hooks with today's
> `pact-message` request, and `serve-variant` for a message with no transport of its kind started
> answers `{ parts }`, the message for the host's test. S2.14 (ADR 0068): both SDKs build one,
> `janus.message(d).given(..).contents({ metadata, body })` (and `.request(..)` for a synchronous
> message), its body declared JSON unless `content` names a type, and `execute` of a message starts
> no mock and hands the closure a `ReceivedMessage`. S2.5c: `pact-janus/pact` has pact-js's message
> consumer API (`addAsynchronousInteraction`, `addSynchronousInteraction`, `MessageConsumerPact`, the
> body handlers), whose builders record the `pact_ffi` message calls `add-pact-interaction` now makes.
> S2.15: an example that is octets is served as octets, not as its base64 text: a slot whose
> shape's example is `base64` is generated as octets and recorded as `base64`. S2.16 (ADR 0071):
> `janus upgrade` writes a `Content-Type` with no rule as the HTTP component's `http:media-type`,
> compared as a media type as v1–v4 compare it. S1.38 (ADR 0072): `integer` and `decimal` read a
> number's kind from how it is written, as today's verifiers do, so `100.0` is a decimal and not an
> integer; equality still holds `100` and `100.0` to be one value. S1.39:
> `janus upgrade` converts every rule on a map, an `eachKey` and an `eachValue` in either order as one
> `each-entry`, and reports by name any it has no place for. S1.40: so it does a list's, an `eachValue`
> as `each-like`'s items and the size rules beside it as its bounds.
> S1.41 (ADR 0135): a v1–v4 list with a rule is compared index by index, as today, an element past the
> pact's last with its first, by `legacy:for-each-by-index` where the positions differ; `janus upgrade`
> writes such a list as an `array` of the pact's length, reported as `rule-narrowed`.
> S2.13 (ADR 0069): a transport holds every arming of its kind until its variant is reported, and an
> arrival goes to the arming it matches best (most plan actions passed, then first armed), or fails
> the closest; the facade's `executeTest` serves every interaction pact-js would serve.
> S2.5b (ADR 0070): `janus-facade` (`sdks/jvm/facade`) is pact-jvm's Java DSL and JUnit 5 consumer
> extension, ported under `io.pact.janus.facade.`, building what pact-jvm builds and submitting it as
> `add-pact-interaction` calls. pact-jvm's Java `consumer/junit5` tests run on it, their imports
> changed, and `compareContracts` holds each contract to `janus upgrade` of pact-jvm's pact;
> `consumer-test-migration.md` has each primitive's verdict. S2.17 (ADR 0073): a rule `pact_models`
> reads as a plugin's, in a pact that names no plugin (pact-jvm's `ignore-order`), upgrades to the
> `pact` component's operator of its name, with no requirement, so its interaction fails by name as
> the pact does, reported as `rule-unmapped`. S2.18: a `flow:or` that passed is not failed by an
> alternative it did not need; those stay in the executed plan and are not mismatches. S2.8 (ADR 0074):
> a transport declares its credential members (HTTP: `authorization`, `proxy-authorization`, `cookie`,
> `set-cookie`); a contract records them as `"[redacted]"` and lists them under `redacted`, unless a
> session's `config.redaction` keeps them, and no report repeats a value found under one. S2.10
> (ADR 0075): an XML element's `#text` is its text as written, CDATA contents included, and `#trimmed`
> beside it is today's reading, which the v1–v4 compiler and `janus upgrade` compare. S2.6 (ADR 0076):
> a conformance case may name a subject, a test in one language beside it, for a spelling data cannot
> carry; a `facade` case is run by the SDK whose language `conformance/facades.json` gives its facade,
> and the lint holds every `kept` row of the migration notes to a case naming it. 30 facade cases
> cover pact-js's and pact-jvm's 98 `kept` rows, pinning what each recorded. A failed test's result
> also says `exercised: false` when nothing called the mock, which both facades print. S2.19 (ADR 0078):
> the test-framework integrations are conformance cases, a `framework` case's subjects keyed by the
> frameworks `conformance/frameworks.json` names (Jest from CommonJS and as ES modules, Vitest, JUnit 5,
> Spock). Each driver runs a subject in a project of its own, through the framework's own runner, in a
> process of its own; the consumer suite's contract has one set of bytes from all five. S2.20
> (ADR 0077): a multipart body `pact_ffi` builds is split at its header's boundary, and an optional `content/label` operation lets the multipart component say a
> part's own `Content-Type`, which `match:content-type` on a part's body reads before detecting.
> Stage 3 has started. S3.1 (gate D) decided the DSL's defaults. ADR 0079: `eachLike` is at least one
> element unless it says `{ min: 0 }`, and `janus upgrade` writes a bare v1–v4 array `type` as `min: 0`.
> A list that may be empty is exercised with an element first, and its empty variant has no interior,
> gates on one dimension being alternatives. ADR 0080: an interaction specification's `policy` is
> §3.8's third layer, resolved at `add-interaction` and recorded in the contract, which S3.2's
> `exclude` writes. ADR 0081: a correlation the consumer relies on is a `oneOf`, and the subsumption
> walk splits a provider object by the consumer's alternatives. S3.2 is built: both SDKs' builders have
> `exclude(when, reason)`, the one sampling-policy member the DSL spells, and
> `Documentation/native-dsl-review.md` puts the whole native surface to the community before it
> freezes. S3.3 (ADR 0082): a header is a list only where its shape says so, with the HTTP
> component's `http:list` (`headerList(...)` in both SDKs), which matches its elements however the
> field lines frame them; the transport never splits a header, and joins HTTP/2 `Cookie` crumbs. A
> v1–v4 header's rule applies to each of its values, and `janus upgrade` writes a list header as
> `http:list`. A contract writes a component operator's members by name. S3.4 (ADR 0083): v1–v4 read
> parameters only in `Accept` and `Content-Type`, as media types element by element; the legacy compiler
> now does (`legacy:header-value`, and `legacy:header-text` for every other header), and `janus upgrade`
> writes an `Accept` of one media type as `http:media-type`. S3.5 (ADR 0084): a consumer session
> created with `events: true` tells each request its mock receives as a `consumer-session/exchange`
> event, which both SDKs log while the test runs; Spock (`where: variant << janus.variants(i)`),
> Vitest and Jest as ES modules (`await janus.variants(i, closure)`) make each variant a test of its
> own, as JUnit 5's `@TestFactory` does. S3.6 (ADR 0085): `generated(of, "pact:Uuid", config?)` in both
> SDKs names a generator on one value, which a mock fills fresh in each reply while the contract records
> the example; `add-interaction` refuses a generator nothing provides, and a `one-of`'s alternative is
> filled too.
> Stage 4 has started, its items reviewed against what stages 1–3 built (S4.7 added; S3.7 moved to
> stage 6 as S6.6). S4.1 (ADR 0086): a provider's own tests record its shape by the operation each
> names (`observe`'s `operation`, the entry's selector, with `pathTemplate`, the HTTP component's
> `http:path`), the answer read as an arrival and its outcome (HTTP's status, a transport's
> `outcome-slots`) kept apart; `finalise`'s `write` has the engine's host write the shape from every
> source's counts. Both SDKs have a `ShapeRecorder`, and `live/recorded-shape` pins what they write.
> S4.7 (ADR 0087): the walk decides the built-in HTTP component's operators, a finite provider by the
> operator's own action and anything wider by the component's `matcher/compare`, for an operator it
> declared `exact` or `conservative` (`MatcherComponent::comparability`); a declared component's stay
> opaque in `janus check` until S5.7. S4.2 (ADR 0088): `janus derive` writes a `derived` provider
> shape from an OpenAPI 3.0 or 3.1 document, an entry per operation and documented status selected as a
> recorded one is, and reports each mapping that loses something, an unstated `minItems` (written as
> `min: 0`) among them; the sample provider's `openapi.yaml` finds what its recorded shape finds.
> S4.4 (ADR 0089): a policy's `provenance` names actions per provenance (`derived: { on-finding: warn }`),
> which beat the plain ones whatever layer set those, and an exemption may select by `provenance`; a
> subsumption report records each matched interaction's provenance. S4.6 (ADR 0090): a message's
> operation is a selector over the part that starts its exchange, an asynchronous message's own
> metadata or body; the kind `message` is recorded as `produce-message` hooks produce it, `observe`
> takes `kind`, and both SDKs' recorders have `observeMessage`; `janus check` decides a message
> contract, its demonstration waiting on S4.3. S4.8 (ADR 0091): `janus derive` reads AsyncAPI 2.x and 3.0 too,
> an entry per message the application sends and per reply it answers a request with, selected by
> the values a message (or its request) fixes on a header or payload member; the address selects only
> where a header fixes it, and a message that fixes nothing, or two that tie, is reported.
> S4.3a (ADR 0092): the broker PR series' site map is `Documentation/broker-pr-series.md`, checked against
> the Ruby Pact Broker's `master` and its Rust port, with S1.3's broker checks run against the port.
> A broker decides through `janus-engine.wasm`, which answers `subsumption/*` under Ruby's `wasmtime` gem
> (`engine/wasm/hosts/ruby/pipe.rb`) and the `wasmtime` crate frame for frame as the native engine does
> (`engine/component-host/tests/engine_wasm.rs`, the Ruby half when `JANUS_RUBY` is set). The artifact
> now registers the HTTP component's matchers, whose transport is behind a default `transport` feature.
> S4.3c has started: row 1, the grey `can-i-deploy` badge, is merged in both
> brokers (pact_broker#1093, pact_broker-rs#23). Rows 2 and 3, a contract published as `specification: "janus"`
> and read by its `$format` behind the brokers' `janus` feature, are pact_broker#1094 and
> pact_broker-rs#24 (`broker-pr-series.md` §7).
> S4.3b is built (ADR 0093): `broker/publish-provider-shape` publishes a provider shape and
> `broker/check-contracts` checks contracts against the shapes their providers published, publishing
> each report beside its shape when asked, each resource found by the link a broker's index
> advertises. A Janus contract is sent as `janus` only to a broker that advertises
> `pb:publish-janus-contracts`. `janus publish` takes shapes, and `janus check --broker-url` takes
> `--provider-version` or `--provider-branch` and `--publish`. The broker half is S4.3d's
> (`broker-pr-series.md` §8): until it exists, the client is tested against `tools/test-servers`'
> `BrokerStandIn`, and the `janus` feature's pact is verified only when `JANUS_PACT_BROKER_JANUS` is set.
> S4.9 (ADR 0094): what a transport kind declares (exchange parts, outcome slots, credential members)
> is `KindDeclarations`, which an embedding with no transport for the kind registers
> (`Engine::register_kind`); `janus-engine.wasm` registers HTTP's (`pact_janus_component_http::kind`),
> so it records an HTTP provider's shape, and redacts an upgraded pact, as `janus-engine` does.
> S4.5 (ADR 0095): `benchmarks/janus` measures a broker's recompute over a generated fleet in the WASM
> embedding and linked natively (`src/fleet.rs`); a broker keeps the WASM artifact and computes a
> missing report for the pair a decision needs, within a time budget, never a fleet at once. A check
> compiles each selector once. S4.11 (ADR 0096): a check passes over an entry its selector's
> constraints rule out (an `equality`'s value, a prefix a component declares through the optional
> `matcher/prefix`, `http:path`'s text before its first parameter) before running its plan, so
> selection no longer grows with a shape's entries; the plans still decide which entry is selected.
> Stage 5 has started, S5.1 split into four (a: recording, b: `wkg`, c: signing, d: generally
> available, after S5.4 and S5.3). S5.1a (ADR 0097): a contract's `metadata.components` and a
> verification summary's `components` name each declared component loaded, by its handshake's name
> and version and the digest a declaration would pin (`Loaded::fetched`); never a file's path, nor
> the engine's own version. S5.1b (ADR 0098): the loader also accepts the CNCF Wasm OCI layout `wkg oci
> push` writes, a Janus component's when its config's `component.exports` names the pipe, checked
> before the layer is fetched; the handshake alone names it (`tests/oci.rs` pushes with `JANUS_WKG`).
> S5.1c (ADR 0099): an `oci` source's `signature` names the signer it trusts (`issuer`, and `identity` or
> a whole-match `identity-pattern`). The loader verifies the Sigstore bundles `cosign sign` attaches as
> OCI referrers, offline, with `sigstore-verify` on `ring`, against the public-good trusted root it
> carries or a declared `trusted-root`, and fails as `signature-missing` or `signature-untrusted`. The
> record names the `signer`, and `janus component pull` takes cosign's flags. `tests/signature.rs`
> signs with a Sigstore made per test, and keylessly with `cosign` when `JANUS_COSIGN` names one (CI).
> S5.4 (ADR 0100, gate F): a content component says what a value operator means for its type, as
> `substitutions` in its handshake's `content-types` entry, and the engine compiles every slot itself,
> pinning included, so a variant is checked at its point whatever decodes the slot (finding 21 closed).
> Plan fragments are withdrawn; an action gets the value and `config.arguments`, normatively.
> S5.3 (ADR 0101): `content/encode` is given the slot's shape, so an empty CSV variant is served as its
> header row. A slot a component cannot decode fails once, at the slot, in the component's words, and no
> node reading it runs; a component that died decoding a reply is `component-failed`; a decode's
> degradations and a declared slot labelled otherwise are `verification/warning`s.
> S5.7 (ADR 0102): `subsumption/check` and `broker/check-contracts` take `components`, and `janus check
> --config` loads a project's, so a declared component's operators are compared as its handshake declares
> (read by the engine; the WASM binding forwards `matcher/compare`). `janus-csv`'s `csv:column` is `exact`.
> S5.6 (ADR 0103): a content component asks for content of another type inside its own in its answer
> (`embedded` on `content/decode` and `content/encode`), and the registry decodes or encodes each through
> the scope's components before asking it again, so the engine stays the only caller and the WIT is
> unchanged. The multipart component asks for every typed part's body, so a declared CSV component reads
> a `text/csv` part; an embedded document is encoded with the part of the shape at its `at`.
> S5.1d (ADR 0104): the component interface is generally available for content and matcher components
> over WASM, and `Documentation/component-author-guide.md` is where an author starts. A handshake that
> declares what no binding calls (a hook, a WASM transport) fails to load
> as `component-invalid`: a WASM transport is S5.15.
> A pact plugin's generators have no contract form until S5.14. The corpus spec §9.4 describes is S5.10.
> `third-party/janus-ndjson` was written by an author who read only the guide; `ndjson_component.rs`
> publishes it with `wkg`, signs it, declares it and finds it recorded. S5.10 (ADR 0105): the engine's
> half of the WASM binding is the kernel's `component::wire`, and the built-in components' conformance
> cases, `corpora/components/<component>/`, run through the native binding and a serialising in-process
> one that reaches them through that code. `janus component check <component.wasm> <cases>...` runs a
> component's own cases through the WASM binding (`third-party/janus-csv/conformance/`).
> S5.2 is split into eight (ADR 0106): today's pact-plugins are bridged by `janus-plugin-bridge`, a child
> process in its own workspace (`plugin-bridge/`), built on `pact-plugin-driver`, so gRPC and protobuf stay
> out of every Janus binary. It speaks the subprocess binding, one process and one component,
> `pact-plugin-<name>`, per plugin. S5.2b (ADR 0108) built the subprocess loader, which `janus` and
> `janus-engine` register: a `subprocess` source is a program, its `args` (no shell) and a `cwd`, the
> configuration's directory unless it names one; out of process the unit of recreation is the process,
> and a timeout or exit names the transport instances that went with it. `third-party/janus-csv-js`, the
> CSV component again in JavaScript, passes the Rust one's conformance cases through it, and
> `janus component check --config <file> <name>` runs a declared component's cases.
> S5.2c (ADR 0109): `plugin-bridge/` is `janus-plugin-bridge <plugin> <version>`, a workspace of its own on
> `pact-plugin-driver`, serving one plugin as the component `pact-plugin-<name>`. It loads the plugin at
> the handshake, contributes `<component>:compare-contents` for a content matcher, a whole body compared
> as the driver compares it for today's verifier, and describes the plugin's catalogue under the
> handshake's `pact-plugin` capability (spec §9.3.1). A plugin it cannot reach is `unavailable`, not a
> mismatch, and the bridge exits so the engine starts a new one. Its conformance cases pass against the
> CSV and protobuf plugins, pinned by digest in `plugin-bridge/pact-plugins.json`, and a Lua fixture plugin.
> S5.2d (ADR 0110): a v1–v4 interaction that needs a plugin is verified through its bridge. Given
> `options.plugin-bridge` (which `janus verify` and `janus explain` set from `JANUS_PLUGIN_BRIDGE`, else a
> bridge beside `janus`), the engine declares `pact-plugin-<name>` for each plugin a pact names, a broker's
> pact's when it arrives; the legacy compiler (`engine/kernel/src/legacy/plugins.rs`, reading the
> `pact-plugin` capability a loaded component keeps) compiles a body a plugin claims to its
> `compare-contents`, and a request body with generators is filled by its `generate-content`. One node can
> report several mismatches: an `error` result's `mismatches`, each `at` a place in the component's words,
> reported as mismatches of their own (`Mismatch.at`). A plugin transport or rule is refused by name
> (S5.2e, S5.2g). `corpora/verifier/plugins/` holds the CSV and protobuf fixtures, agreeing with today's
> verifier.
> S5.2e (ADR 0111): a plugin's transport (`grpc`) is a kind the bridge drives: the plugin
> builds the request from the pact it is sent (`pact`, `key`, `provider-state`), calls the provider and
> compares the answer (in two calls since S5.2i), and the reply is its verdict, which the
> legacy compiler reads with the bridge's `<component>:verdict` and nothing else. A `target.transports`
> binding may be `optional`, held until a component that provides its kind loads; `janus verify` binds
> `--transports` entries that way, and a plugin transport with no binding is reached at the provider, as
> today. `plugin-bridge/examples/area_calculator.rs` is pact-plugins' gRPC provider, which
> `corpora/verifier/plugins/grpc-area-calculator*` verify against (`JANUS_AREA_CALCULATOR`). What a
> hook sees of the exchange, and the plugin's output lines, are S5.2i's (ADR 0114).
> S5.2h (ADR 0112): the bridge is released with the engine, from 0.8.1, as `janus-plugin-bridge-<triple>`
> assets of its `v<version>` release, at the engine's version (which `knope prepare-release` writes into
> `plugin-bridge/Cargo.toml`). `release.yml`'s `plugin-bridge` job verifies a protobuf pact with the
> release's own `janus` and bridge, side by side and with no Rust, before publishing. Both SDKs' verifiers
> declare a bridge as `janus verify` does, from `pluginBridge` / `withPluginBridge` or else
> `JANUS_PLUGIN_BRIDGE`.
> S5.2g (ADR 0113): an interface version 2 plugin's field-level `matcher` and `generator` (pact-plugins'
> `creditcard`) are the bridge's `<component>:match-field` and `<component>:generate-field`, one value each
> through `MatchField` and `GenerateField`. The legacy layer resolves a `MatchingRule::Plugin` a bridge
> provides to that action, its argument the rule's name, values, `mismatch-type` and slot `root`, and fills
> a `Generator::Plugin` request value through `generate-field`; one no bridge provides is refused by name.
> The plugin, which has no release, is pinned by its Lua files' digests (`plugin-bridge/pact-plugins.json`),
> and `corpora/verifier/plugins/creditcard-*` agree with today's verifier.
> S5.2i (ADR 0114): a transport kind that declares `prepares` builds its request in `transport/prepare`,
> before the `before-request` hooks, which see and may change that request and nothing it was built from;
> the send carries both (`prepared-from`). A plugin transport's request is `metadata`, `binary-metadata` and
> `body`, so a request filter adds gRPC metadata as it does for today's verifier. A send's `output` lines, a
> plugin's, are on the interaction's result and in the report, as plain text (`display::plain_text`). A kind
> only a declared component has now has its `credential-members` redacted, and so is each mismatch one
> node found.
> S5.2f is split into four (ADR 0115: f1 the contract form, f2 recording plugin content, f3 a plugin
> transport's mock, whose design needs an ADR, f4 pact-jvm's DSL). S5.2f1 is built: a contract records a
> body a plugin compares as its bridge's `compare-contents` operator, a field-level rule as `match-field`,
> and a plugin transport's exchange as the pact its bridge drives. Each interaction's `plugins` names its
> plugins at their versions, and a plugin's configuration is stored once, by its SHA-256, in the contract's
> `plugin-configurations`, taken out and put back only by `engine/kernel/src/legacy/recorded.rs`.
> `janus upgrade` needs the bridge (`options.plugin-bridge`) to convert such an interaction, and drops it
> otherwise. Write an interaction through `legacy::recorded::redact`, which also redacts the credentials
> inside a transport's pact. S1.1's harness compares the `plugins/` fixtures' contracts too.
> S5.2f2 (ADR 0116) is built: a plugin a pact names owns every body and `transport` its bridge claims, not
> only what `pluginConfiguration` names, which MATT's plugin leaves out. Pass a v1–v4 interaction through
> `legacy::plugins::settle` before `bridged`. A consumer session given `config.plugin-bridge` loads a
> plugin's bridge at a `using_plugin` step, and `interaction_contents` has it configure the interaction
> (`legacy/builder/plugin.rs`, the bridge's `configure-contents`). An armed variant carries the components
> its plan runs, and a mock has a plugin fill its own body for each reply. `pact-janus/pact` has pact-js's
> `usingPlugin`, `pluginContents` and `withPluginContents`; `sdks/typescript/test/plugins.test.ts` needs
> `JANUS_PLUGIN_BRIDGE`, `PACT_PLUGIN_DIR` and `JANUS_AREA_CALCULATOR`, and skips without them unless
> `JANUS_PLUGINS_REQUIRED` is set.
> S5.2f3 (ADR 0117) is built, checked side by side with pact-js 17.1.4: a transport kind that declares
> `hosts` serves a mock of its own, a plugin's. Its variants are armed before `start-transport`,
> which passes them as `exchanges`. The first `report-variant` stops the mock, and the `reply` of that
> `stop` is the result of every variant it served. The bridge reads `GetMockServerResults` before
> `ShutdownMockServer`, and the mock runs in the process that configured its interactions.
> `create_mock_server_for_transport` gives an interaction its plugin's transport, and `pact-janus/pact`
> has pact-js's `startTransport`. `pact_models` keeps rules and configuration in hash maps, so put
> anything from it that a contract records through `contract::canonical::sorted`.
> S5.2f4 (ADR 0118) is built, and with it S5.2: `janus-facade` has the plugin calls of pact-jvm's V4
> `PactBuilder` (`usingPlugin`, `with`) and `@MockServerConfig(implementation = Plugin)`. The engine sets a
> plugin's contents up as the library that asked does: `interaction_contents`' `library: pact-jvm` is
> `legacy/builder/pact_jvm.rs`, and the FFI's set-up is `legacy/builder/plugin.rs`. A test may name a plugin
> with no version, and the bridge then loads the newest. `sdks/jvm/plugin-tests` runs pact-plugins' CSV and
> gRPC tests, and compares each contract with `janus upgrade` of pact-jvm 4.7.7's pact.
> S5.9 (ADR 0119) is built, and its exit waits on a component written outside the core team. A
> declared component's generators and variant dimensions load over both out-of-process bindings. The scope's
> `Contributions` answers a contract's generators (a pact's stay `PactGenerators`) and checks a declared
> one's value against its node, in the shape's form or the slot's decoded one. A contributed point's
> `members` narrow its operator's own and its `value` is produced. `shape/facets.rs` puts checked dimensions
> on the node: run `facets::resolve` on a parsed spec before anything reads its variant space or compiles
> it. A recorded point no longer declared fails its variant. Never add a facet to a published operator.
> S5.14 (ADR 0120): a plugin's generators are generators its bridge contributes, `generate-field` on the
> value and `generate-content` on the body's `compare-contents` node, which `janus upgrade` and a consumer
> session write and a verifier and a mock fill. A bridge's values are not checked. A generator on a slot
> carried as octets fills it whole (`fresh::fill_octets`), and a mock fills a plugin's body from its shape:
> ADR 0116's `Fill` is gone. A verifier fills only the request.
> S5.13 (ADR 0121): a declared component may be a hook. Both out-of-process bindings forward `hook/invoke`,
> and a `component` hook finds a declared component by name, or a built-in (`oauth2`). The engine runs a hook component only
> at the points its handshake's `hook-points` declare (else `hook-unavailable` before the run), applies a
> change only if the point, the entry and the handshake all allow it (else `hook-change-refused`), and
> bounds the call by the hook's deadline. `third-party/janus-sign` and `janus-sign-js` are the worked hook.
> S5.11 (ADR 0122): a built-in answers `component/hello` too (its crate's `hello()`, served by `wire::serve`),
> and an embedding registers it with `Engine::register_component(NativeComponent)`, which checks the
> handshake as a declared component's is checked; the engine reads a built-in's content types, transport
> kinds, actions, comparabilities, generators and hook points from it and from nothing else. `pact` is a
> built-in every engine registers. A `content-types` entry may be `type/*+suffix`. `engine/hello`'s
> `components.in-tree` lists each built-in, and `corpora/components/<name>/hello.json` pins each handshake.
> Never give a built-in a declaration only the native binding can make: grow the handshake instead.
> S5.12 (ADR 0123): `components/protobuf` is `protobuf`, a declared WASM content component the project
> releases as `janus-protobuf.wasm`, reading the message a type's `message` parameter names from the `.proto`
> files under its `fs` grants (a relative grant is the configuration file's, as a `file` source is).
> `content/compile` may answer `schemas`, which a contract records once each by digest in `content-schemas`
> and the engine gives every later content call for that interaction's slots, so a verifier reads a
> provider's octets with the consumer's descriptors and needs no `.proto`. `janus derive <file.proto>
> --provider <p> --message <m>...` writes a message producer's shape from the component's own mapping.
> Stage 6 has started. S6.1a (ADR 0124) is the Rust SDK, `sdks/rust/`: it spawns `janus-engine` as
> the other two do, and graduates into pact-reference. S6.1a1: `tools/bindings` generates its bindings
> with typify, linked, after `prepare_for_rust` drops what typify cannot read (`if`/`then`/`else`) and
> validation the SDK does not do; a generated type keeps the members it does not name in `extra`.
> S6.1a2 (ADR 0125): the Rust SDK's consumer side passes every conformance case but the provider side's,
> which its report names as `sdk.not-implemented` (`check` is not held to their cases). A refusal Rust's
> types can make is a compile error, so a Rust subject's tests are compiled one by one; `STYLE.md` says
> how each primitive is spelled.
> S6.1a3 (ADR 0126): the Rust SDK has the provider side, `Verifier` and `ShapeRecorder`, and passes every
> case it runs. A verification is driven on a thread of its own and each hook call is handed back to the
> caller, so `verify_async` awaits async handlers on the test's task and leaves its runtime free for a
> provider served on it; `verify` runs them on the test's thread. Its loopback endpoint is on `std::net`.
> S6.1a4 (ADR 0127): a Rust suite is a test file's tests sharing a `static` `Janus` built with
> `finalise_at_exit`, which an `atexit` hook finalises after libtest's last test, failing the run (101) on
> a withheld contract; the crate's only `unsafe` is there (`src/exit.rs`). The framework cases run under
> `libtest` and `tokio`, each subject in a crate of its own by `cargo test`.
> S6.1a5 (ADR 0128): the Rust SDK is the `rust-sdk` knope package, released by `release-sdks.yml` on a
> GitHub release tagged `rust-sdk/v<version>` with its `.crate`, and depended on through the tag
> (`cargo add --dev pact_janus --git <repository> --tag rust-sdk/v<version>`); never crates.io until it
> graduates. `sdks/rust/release-check/` depends on it by git, outside the repository, before publishing;
> 0.1.0 is released.
> S6.1a6 is split into four (ADR 0129: a pact_consumer's HTTP builders, b its messages, c its plugins,
> d pact_verifier's provider API). S6.1a6a: `pact_janus_consumer` (`sdks/rust/consumer/`), whose library
> is `pact_consumer`, is pact_consumer's builders and patterns ported over `pact_models`, so a suite moves
> by renaming its dependency. A mock server is an engine session, its pact added as `add-pact-interaction`
> calls, sent in name order since pact_models keeps them in hash maps; dropping it reports the verdict and
> merges `<consumer>-<provider>.janus.json` into `target/pacts`. pact_consumer's HTTP tests run on it, and
> the `pact-rust` facade's cases cover its `kept` rows.
> S6.1a6b (ADR 0130): its message iterators hand the test each message as `serve-variant` answers it, and
> dropping one fails a message the test never took. On a message, `with_binary_body`'s
> `content_type_header: false` keeps the body's type out of the metadata, which the facade sends.
> S6.1a6c (ADR 0131): the facade loads no plugin. `using_plugin` names it, the session's bridge is
> `JANUS_PLUGIN_BRIDGE`'s, and a builder's `contents` is sent as `interaction_contents` with `library:
> pact-rust`, pact_consumer's set-up (`legacy/builder/pact_rust.rs`); a catalogue entry starts the plugin's
> mock. `sdks/rust/plugin-tests` runs pact-plugins' Rust examples on it, comparing each contract with
> `janus upgrade` of pact_consumer's pact.
> S6.1a6d (ADR 0132): `pact_janus_verifier` (`sdks/rust/verifier/`), whose library is `pact_verifier`,
> is pact_verifier's provider API over the SDK's `Verifier`, a call one run. A `ProviderStateExecutor`
> is a loopback state handler, an `HttpRequestProviderStateExecutor` the `state-change-url` hook
> `janus verify -s` writes, and a mismatch the engine's. The HTTP client options take `follow-redirects`.
> pact_verifier's own tests run on it, and `provider-test-migration.md` has its rows.
> S6.11 (ADR 0133), from the Drift team's feedback (`Documentation/feedback/`): a multipart slot labelled
> with a boundary is split at it, whatever boundary the contract declares, and a body that does not split
> names the boundary it was split at and the one its first delimiter names. S6.12 (ADR 0134): an absent
> value is one mismatch, its `folded` counting the checks under it that found it absent too; the executed
> plan keeps every error.
> S6.13 (ADR 0136): YAML is a built-in component, `yaml`, a body one document read by YAML 1.2's core
> schema. A v1–v4 pact's replies are read as today's verifier compares them, whatever component claims their
> type (`legacy::content::as_compared`), and `janus upgrade` declares a YAML body as `text/plain`, so a new
> content component changes no pact's verdict.
> S1.42 (ADR 0137): a reply no `Content-Type` types is held to the type its octets are detected as
> (`$.response.detected-type`, by `pact_models`' own detection), and a rule on a whole text or binary body is
> applied only when it has content. `janus upgrade` requires the header where the pact's own body would not
> be detected as its type, and writes such a `type` rule as `not-empty`.
> S1.43 (ADR 0138): a v4 asynchronous message's contents' type is expected as its metadata's `contentType`
> too, as today's verifier copies it, but only of a message that states one (`$.message.stated-type`): a
> producer in a test that gives no type is held to its contents alone. A contract still reads it by ADR 0067.
> S1.44: an upgrade finding's `target` is its interaction's place in the contract, set once it is sorted.
> S1.45: a frame the engine cannot read is answered under its id when that can be read, and with an empty one
> otherwise, which an SDK takes as the answer to every request outstanding. S1.46: `janus upgrade` describes an
> interaction with no description by what it is (`GET /orders/1`, `a grpc message`), as a `description-made` finding.
> S1.47 (ADR 0144): a v1–v4 rule about text is applied to a JSON value's text (`legacy:json-text`), so `null` passes
> `.*`; a contract requires text, and `janus upgrade` says so. S1.48: a run's failure says why it ended early in
> every SDK, and a hook failure with no exchange left to fail (`Point::decides_an_exchange`) is a warning.
> S1.49 (ADR 0145): a v1–v4 `contentType` rule is decided from the octets by today's own steps
> (`legacy:content-type`), never by a label, a component or the machine's MIME database; metadata is read as JSON
> by every rule, and a whole text body as text. A contract's `content-type` shape is ADR 0049's.
> S1.50 (ADR 0146): that shape reads a declared or labelled type, but `application/octet-stream` says none, and
> content is then detected: by the built-in `binary` component, which reads nothing, for types with a signature, and by
> `json`, `xml` and `text`. `content/detect`'s `hint` is the type asked about; answer `text/plain` only under it.
> S6.1b (ADR 0139) is the Ruby SDK, `sdks/ruby/`, gem and module `pact_janus`/`PactJanus`, split as S6.1a was.
> S6.1b1: `tools/bindings` renders its bindings itself (`src/ruby.rs`), a class per type that is a view over
> the parsed Hash, over the hand-written `PactJanus::Document`. S6.1b2: the Ruby SDK's consumer side passes every
> conformance case but the provider side's, which its report names as `sdk.not-implemented`, as Rust's did. A
> Ruby subject is an RSpec file whose examples are its tests, run by `rspec` in a process of its own. `execute`
> rescues `Exception`, since a Ruby assertion is no `StandardError`, but for the process ending and a `Timeout`
> around it. S6.1b3: the Ruby SDK has the provider side, `Verifier` and `ShapeRecorder`, and passes every case it
> runs. As ADR 0126 has it, handlers run on the test's thread while the run is driven on another; a `return` in
> one is an error, since it would end the test with nothing verified.
> S6.1b4 (ADR 0140): `pact_janus/rspec` and `pact_janus/minitest` give a suite `use_janus`, `each_variant` and
> `use_shape_recorder`, finalised in `after(:context)` or after the Minitest run, in Rails' forked workers too.
> Run a user's block through `Blocks.outcome`, never `yield` alone: it raises what `aggregate_failures` holds.
> S6.1b5 (ADR 0141): the Ruby SDK is the `ruby-sdk` knope package, released as the Rust one is, on a GitHub release
> tagged `ruby-sdk/v<version>` with its `.gem`, and depended on through the tag (`gem "pact_janus", git: <repository>,
> tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"`); never RubyGems until it graduates. Bundler checks the
> whole repository out, so no path in it may be longer than 150 characters (Windows), which CI checks: keep an
> ADR's file name short.
> S6.1b6 is split into five (ADR 0142: a HTTP consumer tests, b messages, c plugins and gRPC, d the provider side,
> e the 1.x API). S6.1b6a: `pact_janus_facade` (`sdks/ruby/facade/`, its gemspec beside the SDK's) is the pact gem
> 2.x's HTTP consumer API, answering to `require "pact/rspec"`, so a suite moves by its `Gemfile`. Its builders
> record the gem's `pact_ffi` calls, an example's `execute` is one engine session, and a generator's example is
> fixed, so that a second run merges. Where the gem did other than its test said, the facade does what the test
> says. The gem's own specs run on it (`facade/spec`), and the `pact-ruby` facade's cases cover its `kept` rows.
> S6.1b6b: `has_message_pact_between` hands a test the message `serve-variant` answers, its payload and its metadata
> with the headers apart. A message's states keep their parameters as given, without the `contentType` the gem adds.
> S6.1b6c: the gem's gRPC and plugin builders run through `JANUS_PLUGIN_BRIDGE`'s bridge, a message's plugin mock
> started once it is armed (ADR 0117), a description made for one that has none. `sdks/ruby/plugin-tests`, a bundle of
> its own, runs the gem's plugin tests, comparing each contract with `janus upgrade` of the gem's pact.
> S6.1b6d (ADR 0143): the gem's provider side. An example is one run of the SDK's `Verifier`, which has the Rack
> application (WEBrick) or the Gruf services served while it lasts. A String a handler returns is of the type the hook's
> context says is expected (`pact-message`'s `content-type`, which the engine fills). `plugin-tests` runs the gem's own
> provider tests, of its Rails app, by `rake pact:verify` against the gem's pacts and the contracts just recorded.
> The layout and commands below describe the repo as built; trust the repo over this file if they diverge.

## Intended repository layout

```
engine/          Rust workspace members: kernel, built-in component crates, hooks-host —
                 the host side of hooks (loader, exec and http implementations), which lives
                 outside the kernel because it needs a filesystem, a process and a socket — and
                 component-host, the wasmtime loader for out-of-tree WASM components (task 8.1),
                 and the subprocess loader for a component the engine spawns (S5.2b, ADR 0108),
                 outside the kernel because a WASM guest can host neither (ADR 0013);
                 broker-client, the Pact Broker client the kernel's broker trait is implemented
                 by (ADR 0032, S1.3), outside the kernel because it speaks HTTP;
                 http-client, the one HTTP client the HTTP transport's drive role and the broker
                 client send through (ADR 0035, S1.5): reqwest on a current-thread runtime, which
                 starts no thread, configured by the HTTP client options (component-interfaces §5.6);
                 component-text, the built-in content component for `text/*` (ADR 0036, S1.6),
                 registered after component-json by every embedding; component-form, the built-in
                 one for `application/x-www-form-urlencoded` (ADR 0038, S1.21), registered after it;
                 component-xml, the built-in one for XML (ADR 0039, S1.22), registered after
                 component-json and before component-text, so `text/xml` reaches it;
                 component-yaml, the built-in one for YAML (ADR 0136, S6.13), registered beside it;
                 component-binary, the built-in detector of binary types (ADR 0146, S1.50), which
                 declares no content type and so decodes nothing;
                 component-multipart, the built-in one for `multipart/*` (ADR 0040, S1.23),
                 registered after component-form, which asks the registry for each part's body
                 as embedded content (ADR 0103, S5.6), so a declared component reads a part too;
                 and wasm, the engine itself as a WASM component — the offline artifact a release
                 ships (ADR 0023 decision 2, S0.4), a member that is empty on any target but wasm32,
                 holding the HTTP component's matchers and kind declarations but no transport (ADR 0094);
                 its hosts/ruby is the Ruby host a Pact Broker would write (ADR 0092, S4.3a)
cli/             `janus` CLI (verify, explain, upgrade, check, derive)
sdks/typescript/ TypeScript SDK (DSL + Jest/Vitest integration); src/generated/ holds
                 its protocol bindings (task 6.1), src/engine/pin.ts its copy of the engine pin;
                 release-check/ installs a release outside the repository and uses it (S1.36)
sdks/jvm/        JVM SDK (DSL + JUnit 5 integration); the Gradle `bindings` project
                 holds its protocol bindings (task 6.1), and `facade` pact-jvm's consumer DSL
                 (S2.5b, ADR 0070); plugin-tests/, in no release, its plugin DSL against the real
                 plugins (S5.2f4, ADR 0118); release-check/ as for TypeScript
sdks/rust/       Rust SDK (S6.1a, ADR 0124): a Cargo workspace of its own, depending on nothing in
                 ours; src/generated/ holds its protocol bindings, which tools/bindings writes
                 through typify, linked, and prettyplease; src/engine/pin.rs its copy of the engine
                 pin, which tools/engine-pin writes; tests/conformance/ its conformance driver, and
                 tests/provider.rs its provider side under an async runtime (ADR 0126);
                 release-check/ depends on it by git and uses it, as a release does (ADR 0128);
                 consumer/, pact_janus_consumer, its pact_consumer facade, a workspace member
                 whose library is pact_consumer and whose tests are pact_consumer's (ADR 0129);
                 verifier/, pact_janus_verifier, its pact_verifier facade over the SDK's Verifier,
                 whose library is pact_verifier and whose tests are pact_verifier's (ADR 0132);
                 plugin-tests/, in no release, a workspace of its own running pact-plugins' Rust
                 examples on the facade against the real plugins (ADR 0131)
sdks/ruby/       Ruby SDK (S6.1b, ADR 0139): the gem pact_janus, depending on no other;
                 lib/pact_janus/generated/ holds its protocol bindings, over lib/pact_janus/document.rb,
                 lib/pact_janus/engine/pin.rb its copy of the engine pin, which tools/engine-pin writes,
                 and spec/conformance/ its conformance driver; release-check/ depends on it by git, and on
                 its .gem, and uses it, as a release does (ADR 0141); facade/ is the gem pact_janus_facade,
                 the pact gem 2.x's API over it, whose facade/spec holds the pact gem's own specs (ADR 0142);
                 plugin-tests/, in no release, a bundle of its own running that gem's gRPC and plugin
                 tests on the facade against the real plugins (S6.1b6c), and its provider tests with its
                 Rails test app (S6.1b6d)
sdks/bindings.json  Which spec schema sets the SDKs' bindings are generated from
sdks/engine-release.json  The released janus-engine an SDK runs when it is told no other: a
                 version and a SHA-256 per target triple (ADR 0029, ADR 0060)
corpora/         Golden corpora: (spec or pact, expected plan, expected result); components/, each
                 built-in component's conformance cases (spec §9.4 of the component interfaces,
                 ADR 0105), run by tools/corpus through the native and serialising bindings; and
                 verifier/, S1.1's fixture corpus — pacts with the providers that answer them — and its
                 disagreement ledger, disagreements.json
conformance/     The SDK conformance suite (task 6.4): one corpus of cases every SDK runs, in its
                 own language, against a pinned engine — ADR 0017's definition of "conformant".
                 Each SDK's driver lives with its tests; `tools/conformance` checks the corpus
                 and the reports a run writes. cases/facade/ holds the compatibility facades'
                 cases, each a test in its facade's language beside its JSON (ADR 0076), and
                 cases/framework/ the test-framework integrations' cases, a test file per
                 framework that frameworks.json names (ADR 0078)
samples/         Demo subjects (workspace members), e.g. samples/order-service — the sample
                 provider (task 5.6) with deliberate variance, auth and a v3 provider-state
                 endpoint, used by verification tests, M3 and M5. Its pacts/ holds the v3
                 pact of a consumer that has not upgraded, which task 5.4 verifies against
                 it unchanged, and shapes/ the provider shape its own tests recorded
                 (task 7.2) — the other half of M5, which `janus check` reads
demo/            The RFC's whole loop as a runnable walkthrough (task 9.3): web-app/, a TypeScript
                 consumer of samples/order-service; run.sh, which records its contract, verifies
                 it with hooks, runs janus check, widens and fixes it (--ci asserts each step, and CI
                 runs it); demo.tape, the VHS script that records demo.gif
third-party/     Components written as a third party would, from the published interfaces
                 only — each its own Cargo workspace, excluded from ours and depending on
                 nothing in it: third-party/janus-csv, the text/csv content component task 8.1
                 built from the docs (Documentation/prototype/third-party-component-report.md),
                 with its conformance cases in conformance/ (ADR 0105), and third-party/janus-ndjson, the application/x-ndjson one S5.1d's author wrote
                 from Documentation/component-author-guide.md alone (ADR 0104); and
                 third-party/janus-csv-js, the CSV component again in JavaScript with no
                 dependencies, reached through the subprocess binding and held to janus-csv's
                 cases (S5.2b, ADR 0108); and third-party/janus-sign, a hook component that
                 signs each request, with third-party/janus-sign-js, the same hook in JavaScript,
                 held to janus-sign's conformance cases (S5.13, ADR 0121)
components/      Components the project ships that are not built in, each a workspace member (ADR 0123):
                 components/protobuf, the protobuf content component, a cdylib for wasm32-wasip2
                 released as janus-protobuf.wasm and an rlib `janus derive` links for its mapping;
                 its conformance/ cases run through `janus component check` on the file that ships
plugin-bridge/   janus-plugin-bridge (S5.2c, ADR 0106, ADR 0109): one of today's pact-plugins served
                 to the engine as the component pact-plugin-<name> over the subprocess binding. Its own
                 Cargo workspace and lockfile, excluded from ours, so pact-plugin-driver's gRPC, protobuf
                 and Lua never enter a Janus binary; conformance/ holds its cases per plugin, tests/fixtures
                 a Lua plugin its tests load, pact-plugins.json the plugin releases CI runs it against
                 (and the verifier-diff job's plugins/ fixtures, through JANUS_PLUGIN_BRIDGE), and
                 examples/area_calculator.rs the gRPC provider its plugin transport is verified against.
                 Released with the engine, at its version, as janus-plugin-bridge-<triple> (ADR 0112)
spikes/          The prototype's time-boxed experiments: each one's FINDINGS.md, at the path the
                 ADRs cite, and no code (S0.12 deleted it; `b8d5010` is the last commit with it)
benchmarks/      Baseline/trend benchmark harness (task 1.7) — durable, standalone crate
                 (excluded from the workspace; run with `cd benchmarks && cargo run --release`).
                 benchmarks/janus runs the same scenarios against Janus in each embedding
                 (task 9.1, `cd benchmarks/janus && cargo run --release`); it builds engine/wasm
                 with a benchmark-only interface to measure the WASM embedding. Every merge to main
                 runs it in CI and adds a point to the trend chart (S0.3, the Benchmarks workflow;
                 a trend, not a gate — see benchmarks/README.md)
tools/           Repo tooling (workspace members), e.g. tools/schema-compat — the CI checker
                 for the open-world rules every schema under Documentation/specs/ follows,
                 and for the specs' worked examples — tools/bindings, the binding-generation
                 pipeline (task 6.1), tools/conformance, the conformance suite's checker
                 (task 6.4), tools/thinness, the SDK thinness audit (task 6.5) — it reads
                 each SDK's own thinness.json, counts it by layer and budgets the hand-written ones —
                 tools/doc-links, the documentation link check (S0.12) — and tools/engine-pin, which
                 writes sdks/engine-release.json from a release's attested SHA256SUMS (S0.10).
                 tools/sdk-gates is the first three as the one binary a release ships,
                 `janus-sdk-gates` (S0.11, ADR 0030). tools/verifier-diff is S1.1's differential
                 harness: today's verifier and janus verify over corpora/verifier/
                 tools/test-servers holds the servers tests that need a network share (S1.5): a
                 certificate authority made per test, a TLS provider that can demand a client
                 certificate, a forward proxy that records what it carried, and a stand-in for a
                 Pact Broker with the janus feature (ADR 0093), until one built from S4.3d exists,
                 and a provider that answers only a signed request (S5.13).
.changeset/      Change files: what each unreleased change means to someone who pins the engine,
                 and how big it is. `knope prepare-release` consumes them (ADR 0028); knope.toml
                 configures it and CHANGELOG.md is what it writes
Documentation/   The staged plan, ADRs, specs and the charter; prototype/ is the prototype's
                 record — the project plan and each task's report, kept as written (S0.12);
                 guide/ is the user guide, plain Markdown an mdBook (book.toml, SUMMARY.md) builds
                 into the site the `Guide` workflow publishes to GitHub Pages, beside bench/
```

## Build & test commands

Rust (workspace root at the repo root). One non-Rust build requirement: **libclang**, which
`rquickjs`'s bindgen build needs — the kernel embeds QuickJS as the scripted-hook runtime
(ADR 0015), including in the `wasm32-wasip2` build:

```bash
cargo build                                  # build the workspace
cargo test                                   # run all tests
cargo test --package <crate>                 # one crate
cargo test --package <crate> -- name --exact # one test
RUST_LOG=debug cargo test -- --nocapture     # with tracing output
cargo clippy                                 # lint (must be clean)
cargo fmt --all -- --check                   # formatting
cargo build --target wasm32-wasip2           # WASM component build (engine crates)
cargo build --release -p pact_janus_engine_wasm --target wasm32-wasip2   # the engine as a WASM component
```

TypeScript (from `sdks/typescript/`):

```bash
npm ci               # install (npm is the package manager)
npm run build        # compile
npm test             # run tests (Vitest)
npm run lint         # ESLint
```

`npm test` drives a real `janus-engine`: its Vitest global setup builds one with `cargo build` unless
`JANUS_ENGINE` already names the executable. The SDK's DSL is the canonical behavioural specification,
`Documentation/specs/sdk-specification/behavioural-spec.json` — change it there first; `STYLE.md`
records how the TypeScript spelling expresses it.

Rust (from `sdks/rust/`, its own workspace): `cargo test --workspace`, `cargo clippy --workspace --all-targets`,
`cargo fmt --all`. The facade's tests (`consumer/tests/`) run against `JANUS_ENGINE`, else the pinned release.
`cargo test` runs the conformance suite against `JANUS_ENGINE`, or builds this tree's `janus-engine` when
it is not set, and builds each Rust subject's tests in `target/conformance-subjects` (ADR 0125).
`cd plugin-tests && cargo test` runs the facade against the real plugins when `JANUS_PLUGIN_BRIDGE` and
`PACT_PLUGIN_DIR` are set, and skips otherwise, unless `JANUS_PLUGINS_REQUIRED` is set. Name this tree's
engine with `JANUS_ENGINE`: the pinned release may predate what they need.

Ruby (from `sdks/ruby/`, Ruby 3.2 or later): `bundle install` once, then `bundle exec rspec` and
`bundle exec rubocop`. The specs run the conformance suite against `JANUS_ENGINE`, or the pinned release with
`JANUS_ENGINE_RELEASE=1`, or build this tree's `janus-engine`. They run the facade's specs too, in a process of
their own; `bundle exec rspec` from `sdks/ruby/facade` runs those alone. `cd plugin-tests && bundle install &&
bundle exec rspec` runs the facade against the real plugins as the Rust SDK's `plugin-tests` does, and skips as it does.

JVM (from `sdks/jvm/`, JDK 17): `./gradlew build test`. `./gradlew :plugin-tests:check` also runs the facade
against the real plugins, when `JANUS_PLUGIN_BRIDGE`, `PACT_PLUGIN_DIR` and `JANUS_AREA_CALCULATOR` are
set. Otherwise it is skipped, unless `JANUS_PLUGINS_REQUIRED` is set, which makes it fail. The pacts in its
`src/test/resources/pact-jvm` are what pact-jvm wrote running the same tests with the imports changed back.

The SDK conformance suite (plan task 6.4, ADR 0017) is one corpus under `conformance/` that **every**
SDK runs as part of the test commands above, each writing a report to `target/conformance/`. The
corpus is checked in; the reports are build artifacts:

```bash
cargo test -p pact_janus_conformance          # the corpus against its schema and the spec's ids
cargo run -p pact_janus_conformance -- lint   # the same, with a coverage summary
cargo run -p pact_janus_conformance -- check target/conformance/*.json   # did each SDK pass it
```

The checkers read the repository from the working directory, so run them from its root, or name it
with `--spec <dir>`; `JANUS_SPEC` tells the SDKs' own drivers the same. Either may instead be an
unpacked `janus-spec.tar.gz` from a release, whose paths are the repository's (S0.11, ADR 0030).

A conformance id in `behavioural-spec.json` with no case fails the lint, and a case that fails in
either language fails CI. So does a row of `consumer-test-migration.md` or `provider-test-migration.md`
whose verdict is `kept` and which no `facade` case names (ADR 0076): the lint matches a row by its first
cell, verbatim, so rewording one means changing the cases that name it. A facade case's subject is a
test in the facade's language (`.ts` beside the JSON for pact-js, a JUnit class for pact-jvm, a `.rs`
file for pact_consumer, depending on it as `pact_consumer`, an RSpec file for the pact gem); its
pinned contracts are captured with `JANUS_CONFORMANCE_RECORD=<dir>` and read against the row first.
A `framework` case's subjects are keyed by framework (ADR 0078): a `.test.cjs`, `.test.mjs` or
`.test.ts` file Jest or Vitest runs, a JUnit class, or a Spock specification, each written as that
framework's users write a test, naming its tests alike across frameworks (`@DisplayName` on JUnit).
The drivers run each in a scratch project through the framework's own command line or a forked JVM,
so these cases take seconds, not milliseconds. A framework `frameworks.json` names that no case runs
fails the lint. When a case and an SDK disagree and the specification does not settle it, change
`behavioural-spec.json` first — `conformance/README.md` §7.

The thinness audit (plan task 6.5) is the other claim made into a command: every SDK source file
must be classified into a layer in its SDK's `thinness.json` (`sdks/<sdk>/thinness.json`, paths
relative to it), and the hand-written layers stay inside a
budget, so matching logic or orchestration creeping back into an SDK fails the build:

```bash
cargo run -p pact_janus_thinness              # the table, by layer, per SDK
cargo run -p pact_janus_thinness -- check     # the same, as an exit code (CI runs this)
```

A new SDK source file with no layer is an error, not a default — say which layer it belongs to.
Raising a budget is a decision that belongs in the commit message.

The differential verification harness (S1.1) is "exactly as today" made into a number: it runs
today's verifier (`pact_verifier_cli`, at the version `tools/verifier-diff/pact-verifier.json` pins)
and `janus verify` on every pact in `corpora/verifier/` against the same provider, and compares the
verdicts interaction by interaction. Every disagreement is in `corpora/verifier/disagreements.json`
with the plan item or ADR that accounts for it, or CI's `verifier-diff` job fails — and so does an
entry nothing disagrees on any more, so a change that closes a gap deletes its entries. It also
upgrades each fixture's pacts and verifies the contracts, comparing `janus verify`'s verdicts on the
two (S1.19): those differences are in `corpora/verifier/upgrade-disagreements.json`, by the same rules. Its broker
cases (S1.3) publish their pacts to the Pact Broker `tools/verifier-diff/pact-broker.json` pins, a
container `.github/scripts/pact-broker.sh` starts, and compare what each run published too:

```bash
.github/scripts/pact-verifier.sh target/pact-verifier   # the pinned verifier, checksum verified
.github/scripts/pact-broker.sh start                     # the pinned broker (Docker); prints its URL
cargo build -p pact_janus_cli --bin janus
PACT_VERIFIER_CLI=target/pact-verifier/pact-verifier-linux-x86_64 \
  cargo run -p pact_janus_verifier_diff -- run --broker http://127.0.0.1:9292
```

The documentation link check (S0.12) holds every Markdown file in the repository to one rule: a
relative link resolves to a file that exists, and to a heading in it when the link names one. It runs
offline — links with a scheme are not fetched — and as part of `cargo test`:

```bash
cargo run -p pact_janus_doc_links             # every relative link, as an exit code (CI runs this)
```

The user guide (`Documentation/guide/`) is what a user of Janus reads, as opposed to the specifications
and ADRs a contributor reads: how to install it, write consumer tests, verify a provider, use a broker and
`janus check`, and move from Pact, with each example in every SDK's language. A change a user would notice
(a DSL spelling, a CLI flag, a default) updates the guide in the same pull request. Its pages are plain
Markdown that reads on GitHub; `SUMMARY.md` is its table of contents, and a page it does not list is not
in the site. A link inside the guide is relative; a link to anything outside it is an absolute
`https://github.com/rholshausen/pact-janus/blob/main/...` URL, because the site holds only the guide. Build
it with [mdBook](https://rust-lang.github.io/mdBook/), at the version `.github/workflows/guide.yml` pins:

```bash
(cd Documentation/guide && mdbook build)      # the site, into target/guide
(cd Documentation/guide && mdbook serve)      # the same, served on localhost and rebuilt on each change
```

Releases (S0.4, ADR 0028 and ADR 0029) are decided by **change files**, never by commit subjects.
There are five packages (ADR 0060, ADR 0128, ADR 0141): `engine`, `typescript-sdk`, `jvm-sdk`, `rust-sdk` and
`ruby-sdk`. A pull
request that changes what a release ships — the engine's or the CLI's sources or manifests, `Cargo.lock`,
`corpora/`, `conformance/`; an SDK's sources or manifests; the engine pin, which ships in every SDK —
adds a file under `.changeset/` naming each package it ships in, or carries a line
`No-Changeset: <why>` in its description; CI's `Change file` workflow fails it otherwise:

```bash
knope document-change               # asks for the size and a summary, and writes .changeset/<name>.md
knope prepare-release --dry-run     # what the change files gathered so far add up to
```

The size is what the change costs someone who pins the engine: `major`, they must change something
to move to it; `minor`, they can do something new; `patch`, a fix. Before 1.0, `major` moves the
minor version and the other two the patch. The body is the changelog entry, written for an SDK
maintainer deciding whether to move a pin. A release is prepared as a pull request (the
`Prepare release` workflow, or `knope prepare-release` by hand) and made by merging it: `release.yml`
builds `janus-engine`, `janus`, `janus-sdk-gates` and `janus-plugin-bridge` for five target triples,
`janus-engine.wasm`, `janus-protobuf.wasm` and `janus-spec.tar.gz`, runs each SDK's gates from those files
alone, checks that each binary is statically linked and runs, verifies a protobuf pact with the release's
`janus` and bridge (ADR 0112), runs the protobuf component's conformance cases on the file it ships
(ADR 0123), attests every file, and only then tags `v<version>` and publishes. It rehearses everything but the publishing on any pull request that touches it. An SDK
whose version (`sdks/typescript/package.json`, `sdks/jvm/gradle.properties`, `sdks/rust/Cargo.toml`,
`sdks/ruby/lib/pact_janus/version.rb`) has no tag is released by `release-sdks.yml` the same way (S1.36, ADR 0060): its suite against its pinned
engine with no Rust (but the Rust SDK's), its files (`npm pack`'s tarball; `./gradlew releaseFiles`'s
jars, Ivy descriptors and POMs; `cargo package`'s `.crate`; `gem build`'s two `.gem`s) installed by `sdks/<sdk>/release-check`
outside the repository on every operating system (the Rust and Ruby ones depend on the SDK by git at the
commit to be tagged, as a user depends on it by the tag, ADR 0128, ADR 0141), then tagged
`<package>/v<version>` and published, each SDK on its own (`release-sdk.yml`). An SDK is released
against the engine the tree is at: when a release pull request also releases the engine, the SDKs
wait for the pull request that pins it, and merging that releases them. Never push a tag by hand,
and never hand-edit a `CHANGELOG.md`.
An SDK runs the engine `sdks/engine-release.json` names — a version and a SHA-256 per target triple —
unless `JANUS_ENGINE` names another, fetching it on first use (`JANUS_ENGINE_CACHE`,
`JANUS_ENGINE_MIRROR`) and refusing a download with any other digest
(`sdks/typescript/src/engine/release.ts`, whose pin is the generated `pin.ts`; the JVM SDK's
`EngineRelease`, whose pin the build copies into the jar; the Rust SDK's `src/engine/release.rs`, whose
pin is the generated `pin.rs`; the Ruby SDK's `lib/pact_janus/engine/release.rb`, whose pin is the generated
`pin.rb`). Every SDK suite resolves it with `JANUS_ENGINE_RELEASE=1` (S0.10), so a
contributor needs no Rust toolchain for the TypeScript, JVM and Ruby ones, and builds from the tree otherwise;
`JANUS_ENGINE` overrides both. The pin is never edited by hand: after publishing, `release.yml` writes it
and the TypeScript, Rust and Ruby copies, runs every SDK's suite against the release (with no Rust toolchain
reachable, but for the Rust SDK's), and pushes it as the `engine-pin` branch, with a change file for each SDK (or a
line in the changelog entry of an SDK release waiting for it), to open a pull request from. By hand:

```bash
cargo run -p pact_janus_engine_pin -- <version>   # gh attestation verify on SHA256SUMS, then the pin, pin.ts, pin.rs and pin.rb
```

The plugin bridge (S5.2c, ADR 0109) is its own workspace, versioned with the engine and released in its
release (ADR 0112): a change to its sources, manifest or lockfile carries an `engine` change file, and
never edit its version by hand. `cd plugin-bridge && cargo test` runs its tests
against a Lua fixture plugin, downloading nothing; the one that kills a plugin process and the one that
drives the protobuf plugin's gRPC transport against `examples/area_calculator.rs` need
`JANUS_PACT_PLUGINS` to name a directory of the pinned plugins, and skip without it unless `CI` is set.
The verifier-diff harness's gRPC fixtures need `JANUS_AREA_CALCULATOR` to name that example, built with
`cargo build --example area_calculator` there, and so does the CLI's own test of a request filter on it
(`cli/tests/cli.rs`, S5.2i), which also needs `PACT_PLUGIN_DIR` and `JANUS_PLUGIN_BRIDGE`, and skips without
`JANUS_AREA_CALCULATOR`.
Its conformance cases need the pinned plugins and a built `janus`, as CI's `rust` job runs them (Node is
not needed; `jq` and `curl` are):

```bash
.github/scripts/pact-plugins.sh <dir>                    # the pinned csv, protobuf, creditcard and matt plugins, digests checked
cp -r plugin-bridge/tests/fixtures/plugins/lines-0.1.0 <dir>/
(cd plugin-bridge && cargo build)
JANUS_PLUGIN_BRIDGE=$PWD/plugin-bridge/target/debug/janus-plugin-bridge PACT_PLUGIN_DIR=<dir> PACT_DO_NOT_TRACK=true \
  janus component check --config plugin-bridge/conformance/plugins.janus.yaml pact-plugin-csv plugin-bridge/conformance/csv
```

The one test that still builds Rust is the TypeScript CSV consumer's (`third-party/janus-csv`);
`JANUS_CSV_COMPONENT` names a `janus_csv.wasm` built elsewhere instead, as CI's `sdks` job does.
CI runs the suites through `.github/scripts/without-rust.sh <command>`, which leaves every directory
holding `cargo`, `rustc` or `rustup` off `PATH` and checks they no longer run; run a suite through it
locally to see what still reaches for Rust.

Generated protocol bindings (plan task 6.1) — the SDKs' typed views of the spec schemas
`sdks/bindings.json` names, checked in and **never hand-edited**. Regenerate after any change to
those schemas (needs Node, with `npm ci` done in `sdks/typescript/`, and JDK 17); CI regenerates
and fails on any diff:

```bash
cargo run -p pact_janus_bindings -- generate                    # every SDK
cargo run -p pact_janus_bindings -- generate --only typescript  # or --only jvm, rust or ruby
janus-sdk-gates bindings --spec <unpacked janus-spec> generate --only jvm --sdk .   # one SDK, from a release
```

The `janus` CLI (`cli/`, plan task 5.5; its command line is declared once, with clap, in
`cli/src/args.rs`) drives the engine **through the protocol** — it builds frames and reads frames
back, never the kernel's Rust API, so anything a command cannot do is a finding about the protocol
first:

```bash
janus verify <contract-or-pact>... --provider-url <url> [--config verifier.janus.yaml]
             [--variant <id>] [--explain-failures] [--output text|json]
             [--base-path <p>] [-H <KEY=VALUE>]... [--request-timeout <ms>] [--connect-timeout <ms>]
             [--disable-ssl-verification] [--ca-cert <pem>]... [--client-cert <pem> --client-key <pem>]
             [--proxy <url> [--no-proxy <hosts>]] [--http-version 1.1|2|negotiate]   # S1.5, ADR 0035
             [--transports <name:port[/path]>]...   # where HTTP interactions and messages go (S1.7, ADR 0046)
             [-s <state-change-url> [--state-change-as-query] [--state-change-teardown]]   # write the state hooks
             [--filter-description <re>] [--filter-state <re> | --filter-no-state] [-c <consumer>]...
             [--exit-on-first-error]   # today's options (S1.13, ADR 0053); --hostname/--port for --provider-url
janus verify --broker-url <url> --provider-name <name> --provider-url <url>
             [--consumer-version-selectors <json>]... [--consumer-version-tags <t,...>] [--enable-pending]
             [--include-wip-pacts-since <date>] [--ignore-no-pacts-error] [--retries <n>]
             [--provider-version <v>] [--provider-branch <b>] [--provider-tags <t,...>] [--publish]
             [--build-url <url>] [--user <u> --password <p> | --token <t>]   # today's spellings (S1.13); --broker-* aliases
janus verify --url <pact-url>... | --webhook-callback-url <pact-url>   # pacts by URL, published when a broker served them
janus check <contract-or-pact>... [--provider-shape <path>]... [--verification <file>]...
            [--policy <file>] [--on-finding warn|block] [--on-review warn|block]
            [--as-of <YYYY-MM-DD>] [--output text|json] [--config verifier.janus.yaml]   # declared components (S5.7, ADR 0102)
            [--broker-url <url> (--provider-version <v> | --provider-branch <b>) [--publish]
             [--broker-username <u> --broker-password <p> | --broker-token <t>]]   # shapes from a broker (S4.3b, ADR 0093)
janus explain <document.json> [--index N | --description <text>] [--variant <id>] [--spec] [--plan] [--executed <values.json>]
              [--config verifier.janus.yaml]   # the components a run would load (S1.12, ADR 0050)
janus upgrade <pact.json> [--write <file>] [--quiet] [--exclude-pending] [--output text|json]
janus derive <openapi|asyncapi document> [--provider <name>] [--base-path <p>] [--assume-non-empty]
             [--write <file>] [--quiet] [--output text|json]   # a derived provider shape (S4.2, ADR 0088; S4.8, ADR 0091)
janus derive <file.proto> --provider <name> --message <name>... [-I|--import-path <dir>]...   # S5.12, ADR 0123
janus publish <contract-pact-or-shape>... [--consumer-app-version <v>] [--provider-app-version <v>] --broker-base-url <url>
              [--branch <b>] [--tag <t>]... [--build-url <url>]
              [--broker-username <u> --broker-password <p> | --broker-token <t>]   # pact-broker publish's spellings
janus component push <component.wasm> <reference> [--output text|json]
janus component pull <reference> [--digest <sha256:...>] [--output text|json]
                     [--certificate-identity <id> | --certificate-identity-regexp <re>]
                     [--certificate-oidc-issuer <url>] [--trusted-root <file>]   # who signed it (S5.1c, ADR 0099)
janus component check <component.wasm> <case-or-dir>... [--output text|json]   # its conformance cases (S5.10, ADR 0105)
janus component check --config verifier.janus.yaml <name> <case-or-dir>...    # a declared one, a subprocess too (ADR 0108)
janus completions <shell>
janus version                      # every command also takes --log-level <level>, --no-colour, --error-chain
```

Exit codes are part of the surface: `0` the command did what it was asked, `1` the *subject* failed
(a verification found mismatches — an answer, not an error), `2` the command could not run,
which includes every usage error. The flag spellings are a surface too: S1.13 maps today's
verifier options onto them, so renaming one is a breaking change with a change file. The CLI's
own tests pin both: `cli/tests/cmd/` holds trycmd cases — every `--help`, the usage errors, the
offline commands — and `cli/tests/cli.rs` the runs that need a provider or a registry, compared
whole with snapbox where the output is the CLI's own. After a deliberate change,
`TRYCMD=overwrite` and `SNAPSHOTS=overwrite` refresh them; read the diff. On a terminal, the output
is coloured (S1.31): from one palette, `cli/src/style.rs`. Text the engine wrote — plans, the
`check` page, mismatch messages, and `verify`'s whole report, which the engine lays out
(`engine/kernel/src/protocol/report.rs`, ADR 0059) so every SDK prints the same one — is coloured from the segments the engine marks it with (S1.34,
engine-protocol spec §2.7, `cli/src/highlight.rs`), which a command asks for only when it prints
text: never parse the engine's text to style it. Style text where it is built and print it with `outln!`/`errln!`, whose
streams strip the colour off a terminal, under `NO_COLOR` and with `--no-colour`; never print
styled text another way. The tests run without colour whatever `CLICOLOR_FORCE` says, and a test
that asks for colour also checks that the colour is all that differs.

`check` (plan task 7.4) decides rather than tests: it reads documents that already exist — the
consumer contracts or v1–v4 pacts, the shapes a provider published, and the summaries
`janus verify --output json` wrote — and answers `can-i-deploy` over them, so it needs no provider
running. Its policy (design 2.8 §7) resolves in layers: the specification's defaults, then
`--policy`'s document, then `--on-finding`/`--on-review`. `block` is exit 1 — the subject failed,
not the command. Both severities default to `warn` (ADR 0016).

Out-of-tree components (plan task 8.1, design 2.6 §10) are **declared**, never discovered: a
`components` list in the project configuration (`verifier.janus.yaml` for `janus verify --config`;
the SDKs' `components` option on the consumer side), each entry naming its source — `file` is a
local `.wasm` implementing `Documentation/specs/component-interfaces/wit/component.wit`, `oci` a
registry reference (plan task 8.2, ADR 0021) with a `digest` to pin it, `subprocess` a program
spawned over the protocol's stdio framing (design 2.6 §9.3, S5.2b, ADR 0108): `reference` is the
program, `args` its arguments, through no shell, and `cwd` where it starts, the configuration file's
directory unless it says otherwise. The engine starts it with an empty environment plus its `env` grant,
bounds every call with a deadline that ends in a kill, and starts it again for the next call; the tests
that need Node skip without it unless `CI` is set. A declared component may contribute a transport,
looked up by the `kind`s its handshake names, or be a hook, which a hook entry's `run: { kind: component }`
names, run only at the points its handshake's `hook-points` declare (ADR 0121). A declared content component may say what a value
operator means for its content type (ADR 0100): its handshake's `content-types` entry has
`substitutions` (`"integer": "csv:integer"`), and in a slot it decodes the engine compiles the shape
itself, pinning included, emitting the component's action, run through `matcher/apply`, where the
operator's core one would be. The loader refuses a substitution it cannot honour as `component-invalid`.
A component writes no plan: plan fragments (ADR 0022) are withdrawn, and `content/compile` only lets a
component refuse a shape, as `compile-failed`. `janus`
and `janus-engine` both register the WASM and subprocess loaders (`engine/component-host`), and
`engine/hello` says so (`components.loaders`). A declared component that cannot be loaded, or an interaction requiring
one nobody declared, fails before anything runs, as `component-unavailable` naming it. The worked
third-party component is `third-party/janus-csv`: its own workspace, built with
`cargo build --release --target wasm32-wasip2` from its directory, and built again by the tests
that load it.

The broker client's own tests replay a scenario recorded from the pinned broker
(`engine/broker-client/tests/recorded/pact-broker.json`, offline, on every system); CI's
`verifier-diff` job records it again and fails on any difference. After a deliberate change, or a
new broker pin, record it with the broker running and read the diff:

```bash
RECORDINGS=overwrite JANUS_PACT_BROKER=http://127.0.0.1:9292 cargo test -p pact_janus_broker_client --test recorded
```

The weekly `Latest Pact Broker` workflow runs every one of these broker checks against
`pactfoundation/pact-broker:latest` (`PACT_BROKER_IMAGE` tells `pact-broker.sh` which image, and
`JANUS_PACT_BROKER_ANY_VERSION=1` lets the recording be of another version), so a broker release
that changes what clients see is found before the pin moves to it.

The client also has a consumer pact of its own with the Pact Broker (`engine/broker-client/tests/pact.rs`,
written with `pact_consumer`): every run writes it and checks the client against it, and with
`JANUS_PACT_BROKER` and `PACT_VERIFIER_CLI` set, as in that job, today's verifier verifies it against the
pinned broker, each provider state set up through the broker's API. `.cargo/config.toml` sets
`PACT_DO_NOT_TRACK`, so no test run sends `pact_consumer`'s usage metrics.

`janus publish` (S1.3) publishes through the engine's broker client (`broker/publish-contracts`), as
`verify --broker-url` fetches through it: no command speaks the Pact Broker's API itself. Its live
tests run against the pinned broker when `JANUS_PACT_BROKER` names it (CI's `verifier-diff` job), and
skip otherwise.

`janus component push|pull|check` (plan task 8.2, S5.10) and `janus derive` (S4.2, ADR 0088) are the
commands that do not speak the protocol — publishing or checking a component is not an engine operation,
and nor is deriving a shape from a type document. `check` loads a component as a run does and runs its
conformance cases through the WASM binding with the kernel's runner (`component::conformance`), the one
`tools/corpus` runs the built-in components' cases with (ADR 0105). `push` writes the artifact's config from the component's own
handshake; `pull` fetches into the cache, checks every byte, and prints the pinned declaration. A pin
is fetched by digest alone and a second run fetches nothing. Loopback registries are plain HTTP.
A run's registry credential is its declaration's `source.auth`, `${VAR}`-interpolated by the loader
(ADR 0052): a run reads no environment for it. Only `push` and `pull`, which have no configuration,
read `JANUS_OCI_USERNAME`/`JANUS_OCI_PASSWORD`. The cache is `JANUS_COMPONENT_CACHE`
(default: the user cache directory's `pact-janus/components`). The OCI tests run against an in-process
registry that tampers on request, and against a real one when `JANUS_OCI_REGISTRY` names it
(`docker run -d -p 5000:5000 registry:2`, then `JANUS_OCI_REGISTRY=localhost:5000`; CI does this), and
push with the Bytecode Alliance's `wkg` when `JANUS_WKG` names one (`cargo install wkg --locked --version
0.16.2`; CI does this too), since the loader reads the CNCF Wasm layout `wkg` publishes (ADR 0098).
Signatures (ADR 0099) are tested against a Sigstore each test makes (`tests/support/sigstore.rs`), and,
with `JANUS_COSIGN` naming `cosign` and `JANUS_OCI_REGISTRY` a registry, signed keylessly against the
public-good instance as the running GitHub workflow, which only CI can do (it pins `cosign` 3.1.4).

`janus-engine` (the subprocess embedding, `cli/src/bin/janus_engine.rs` — ADR 0023, every SDK's primary embedding): built by the
normal `cargo build`/`cargo test` above (`cargo build -p pact_janus_cli --bin janus-engine`
targets it alone). Its own protocol-level Node test client — plan task 4.5's "thin test client
speaks the protocol directly," not an SDK, and deliberately outside `sdks/` — lives at
`cli/tests/janus-engine-node/`: `npm install` once, then `npm test` (rebuilds the binary itself
via `cargo build` in a `beforeAll`, so it never runs against a stale one). It installs the
`tracing-subscriber` the kernel's own `tracing` facade needs (this file's Rust conventions below);
`RUST_LOG=trace janus-engine` logs every frame `Engine::dispatch` sees in both directions to
stderr (stdout stays frames-only), with every broker credential redacted: an `auth` member keeps
only its `kind` and a `url` loses its user information. With `JANUS_LOG_FORMAT=json`, each event is
a JSON line instead (`level`, `target`, `fields`), which the JVM SDK reads to log the engine's events
through SLF4J (ADR 0061). Both binaries also cap the HTTP library's
own logging at `debug` however much is asked for (`cli/src/logging.rs`), because at `trace` it dumps
request bytes, `Authorization` headers included. `cli/tests/cli.rs` runs both commands at `trace`
behind an authenticating door in front of the pinned broker and fails if a credential appears in
anything they print.

## Architecture rules

- **The kernel knows nothing about HTTP or JSON.** Transports, content handlers, matchers/generators and
  hooks are components behind the interfaces in the component-interface spec — including the built-in
  ones. If a change leaks protocol- or content-specific knowledge into the kernel, stop and flag it
  (plan task 3.8 tracks exactly this). The one exception is `engine/kernel/src/legacy/`, the v1–v4
  compatibility layer: a v1–v4 pact is HTTP and JSON by specification, so reading one, compiling its
  matching rules and upgrading it live there and nowhere else (S1.11). Outside it, the kernel names
  no `pact_models` type but the two `engine/kernel/tests/boundary.rs` allows. A new use is either moved
  behind the boundary or added there with its reason.
- **Errors are values at the engine boundary.** Panics must never cross the protocol; every operation
  returns structured errors. An error's causes are its `chain`, layer by layer (ADR 0054), never
  joined into a string where it is produced: lift a library's `source()` chain with
  `chain::layers_of`, and give an error causes with `caused_by`. Sessions are the only resource — no per-object cleanup calls. A plan node
  the engine's own compilers did not build — a plan document read back — is not trusted: the interpreter reads an action's children by position, so every core action has a
  least child count in `engine/kernel/src/plan/actions.rs`, and a new action is added there first.
- **SDKs are thin.** No matching logic, no orchestration beyond the protocol operations, in any SDK.
  Generated protocol bindings are never hand-edited — regenerate them via the binding pipeline.
- **Corpora are load-bearing.** Any change to matching behaviour must change `corpora/` in the same
  commit, and so must any change to what a built-in component answers (`corpora/components/`, ADR 0105). CI runs plans against the corpora; a behaviour change without a corpus change is a bug.
  The same holds one layer up: a change to what an SDK's DSL does belongs in the behavioural
  specification and `conformance/` — every SDK runs that corpus, and "conformant" means passing it
  (ADR 0017).
- **A change that ships says so, in a change file.** The version and the changelog come from
  `.changeset/`, not from commit subjects (ADR 0028). The `v<version>` tag and the release's asset
  names (`janus-engine-<triple>`, `janus-<triple>`, `janus-sdk-gates-<triple>`,
  `janus-plugin-bridge-<triple>`, `janus-engine.wasm`, `janus-protobuf.wasm`, `janus-spec.tar.gz`,
  `SHA256SUMS`; ADR 0030, ADR 0112, ADR 0123) are what SDKs
  pin against: changing one is a superseding ADR, not an edit to a workflow. No release step may need
  a credential that outlives a workflow run (ADR 0028 decision 8, ADR 0029).
- **Documents are cited by path, so links are load-bearing too.** Every relative link in the
  repository's Markdown must resolve, to a file and to a heading when it names one; moving or renaming
  a document means fixing what cites it in the same commit. `spikes/` holds each spike's `FINDINGS.md`
  and no code (S0.12): the findings stay where the ADRs cite them, and nothing new is added there.
- **The codename is a codename.** "Janus" is renamed by one command, `.github/scripts/rename.sh <name>`,
  which the weekly `Rename rehearsal` workflow runs on a throwaway checkout (S0.5, ADR 0031,
  `Documentation/codename.md`). Anything new may carry the name; the script finds it. The exception
  is a name the engine **reads back from a document that outlives it** — a `$format`, a media type,
  an exported interface, something a user's configuration or script spells: define it in
  `engine/kernel/src/persisted.rs` and read it with `reads()`, never against a literal, or documents
  written before the rename stop being readable. The rehearsal cannot catch a literal: it renames it.

## Rust conventions

- Rust edition 2024, latest stable toolchain; `cargo clippy` clean.
- Logging via `tracing` / `tracing-subscriber` (not `log`); async via `tokio` (not on WASM paths).
- Test helpers: `rstest`, `expectest`, `pretty_assertions` — follow these before introducing new ones.
  A command's output is tested as a snapshot: `trycmd` for cases that need nothing running, `snapbox`
  inside a Rust test for the rest. Elide text the engine owns (`corpora/` pins it).
- Engine crates that ship as WASM components must build for `wasm32-wasip2`; keep native-only
  dependencies (`tokio`, `reqwest`, raw sockets) out of those crates or behind target-gated features.
- Everything builds and is tested on Linux, macOS and Windows (S0.2; CI runs all three). Never read
  meaning out of a path's separator or spell one in an expected value — compare components, or
  normalise to `/` where the path is an identifier. No Unix-only API or `/bin/...` path without a
  Windows answer. `.gitattributes` pins text to LF in every checkout; keep it that way.

## TypeScript / JavaScript conventions

- TypeScript everywhere in SDK and tooling source; `strict: true`, no `any` in exported API surfaces.
  Plain JavaScript only in generated output.
- ESM modules; target the active Node LTS.
- Tests with Vitest; lint with ESLint + Prettier defaults. Keep devDependencies lean — this is a
  prototype of a *thin* SDK, and every dependency is part of the story it tells.
- The public DSL surface follows the RFC's consumer example (`optional`, `anyOf`, `oneOf`, `eachLike`,
  `janus.execute(interaction, async (mock, variant) => …)`); changes to it belong in the SDK
  specification first, not directly in code.

## Commit messages

Conventional Changelog format: `feat:`, `fix:`, `chore:`, `docs:`, `refactor:`, `test:`.

## Reference material

- The RFC: pact-foundation/roadmap PR #146 (local checkout usually at `../roadmap/rfc/0000-pact-mkii.md`).
- `pact-reference` (usually checked out as a sibling directory) supplies `pact_models` (v1–v4 pact file
  model, a dependency) and the v2 matching engine prototype in `rust/pact_matching/src/engine` (forked as
  the kernel starting point — see the reuse-inventory report and ADRs). Read it for context; do not copy
  code from it without recording provenance in the commit message.
