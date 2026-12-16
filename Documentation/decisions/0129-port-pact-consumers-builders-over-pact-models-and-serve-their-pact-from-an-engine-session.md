# 0129 — Port pact_consumer's builders over pact_models, and serve their pact from an engine session

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a6a; S6.1a6b, S6.1a6c and S6.1a6d build on it
- **Evidence**: pact-reference at `e441f98c` (pact_consumer 1.4.11): its builders
  (`rust/pact_consumer/src/builders/`), patterns (`src/patterns/`), mock server (`src/mock_server/`),
  manifest, and its HTTP tests (`tests/tests.rs`), which run on the facade
  (`sdks/rust/consumer/tests/tests.rs`); pact_models 1.3's public API;
  [ADR 0066](0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md),
  [ADR 0070](0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md),
  [ADR 0076](0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md),
  [ADR 0125](0125-a-conformance-report-names-the-primitives-its-sdk-does-not-implement-and-a-rust-subjects-tests-compile-one-by-one.md)

## Context

S6.1a6 is the Rust SDK's compatibility facade: pact-reference's `pact_consumer` and `pact_verifier`,
over the engine. It is S2.5's work again, and as large: pact_consumer alone has HTTP interactions, two
kinds of message, plugins and an async builder, and pact_verifier's provider API is as wide again. So it
is split, as S2.5 was, and this decision is for the first part, pact_consumer's HTTP builders, patterns
and mock server.

pact_consumer, like pact-jvm, calls no FFI. Its builders build `pact_models`' model: each method puts an
example in a part and a rule or a generator at a path, by category, as a pact writes them. ADR 0070
decided pact-jvm's facade: port the builders, and submit what they build as the `pact_ffi` calls
`add-pact-interaction` makes, which the engine converts as `janus upgrade` converts a pact.

pact_consumer differs from pact-jvm in two ways that matter here. Its API is written in pact_models'
types: `build()` answers a `Box<dyn Pact>`, `given_with_params` takes a `serde_json::Value`,
`body_generator` a `pact_models::generators::Generator`, and a suite names pact_models itself, for
`PactSpecification` or to read a pact back. And pact_models is published as a crate of its own: the
model, its parsers and its writers, with no matching engine and no mock server. pact-jvm's model ships
in its core, beside its matching engine, which is why ADR 0070 ported it rather than depending on it.

Cargo also renames a dependency: `pact_consumer = { package = "...", ... }` makes another crate answer
to `pact_consumer` in a suite's source.

## Decision

1. **The facade is `pact_janus_consumer`, a crate of the Rust SDK's workspace, whose library is named
   `pact_consumer`.** A suite moves by its manifest alone: `pact_consumer = { package =
   "pact_janus_consumer", git = ..., tag = "rust-sdk/v<version>" }`, and its `use pact_consumer::...`
   stand. It is released with the SDK, from its tag (ADR 0128), and at its version. pact_verifier's
   facade will be `pact_janus_verifier`, named `pact_verifier` (S6.1a6d). Which names they ship under in
   pact-reference is the graduation's to decide (S6.1a).
2. **It ports pact_consumer's builders and patterns, and depends on pact_models.** The builders and
   patterns are pact_consumer's, from the commit above, with their names, their docs and their
   doctests, and build the pact_models pact pact_consumer's build. pact_models is the model alone,
   in the types the API is written in. The facade depends on none of `pact_matching`,
   `pact_mock_server` or `pact-plugin-driver`, so no second matching engine enters a suite's build.
   The plugin and message parts are left out until S6.1a6b and S6.1a6c port them.
3. **What it built reaches the engine as `add-pact-interaction` calls, and records the same bytes on
   every run.** An interaction is the calls ADR 0070 decision 2 names: `upon_receiving`, `given` and
   `given_with_params`, `with_request`, `with_query_parameter`, `with_header_v2`,
   `response_status_v2`, `with_binary_body` with the body's octets (and `content_type_header: false`),
   and `with_matching_rules` and `with_generators` as a V3 pact writes them. pact_models keeps headers,
   query parameters, rules, generators and a `json_pattern!`'s members in hash maps, whose order differs
   from run to run, so the facade sends each in name order, which is the order pact_consumer's JSON
   wrote them in. Otherwise two runs would record two sets of bytes, and merging them into one contract
   (ADR 0065) would be a `contract-conflict`.
4. **A mock server is an engine session.** `start_mock_server` starts the engine (`JANUS_ENGINE`, else
   the release the SDK pins), opens a session, starts its HTTP transport at the configured address, adds
   each interaction and arms its one variant, `base` (ADR 0066 decision 4). Dropping the mock server
   reports each variant's verdict, failed if the test is panicking and passed otherwise (ADR 0064), and
   has the engine write `<consumer>-<provider>.janus.json` in merge mode, where pact_consumer wrote its
   pact (`with_output_dir`, else `PACT_OUTPUT_DIR`, else `target/pacts`). If anything the mock received
   was wanting, or an interaction was never called, it panics with pact_consumer's heading, `Mock server
   <consumer>/<provider> failed verification`, and the engine withholds the contract. `status()` and
   `metrics()` are not provided, because the engine says what its mock found when the test ends.
   A TLS mock, CORS pre-flight, a transport configuration and a plugin's catalogue entry are refused by
   name. The SDK gives the facade the engine through a hidden module, `pact_janus::__facade`, which
   the thinness audit counts in the facade layer.
5. **Its conformance cases are the `pact-rust` facade's**, in `conformance/facades.json`, their verdicts
   the pact_consumer section of `consumer-test-migration.md`. A subject is a Rust test that depends on
   the facade by the renamed dependency, as a suite that moved does. Its tests share one
   `PACT_OUTPUT_DIR`, which the driver reads the case's contracts from. ADR 0076's tripwire, a compiled
   language whose subject needs a build of its own, was met by ADR 0125's scratch crate, which builds
   each test on its own.
6. **S6.1a6 is split into four.** S6.1a6a is this decision's. S6.1a6b is pact_consumer's messages, S6.1a6c
   its plugins, and S6.1a6d pact_verifier's provider API over the `Verifier`.

## Alternatives considered

- **Port pact_models' types too**, as ADR 0070 ported pact-jvm's model. The facade would depend on no
  pact-reference crate. But every signature that names a pact_models type would name another, so a
  suite that names pact_models, to read a pact back or to give a `Generator`, would stop compiling, and
  moving would no longer be a manifest change. The facade would also carry a second copy of a model
  pact-reference maintains.
- **Depend on pact_consumer for the builders.** The facade would be a mock server and a converter. But
  pact_consumer depends on pact_matching and pact_mock_server unconditionally, so a suite would build a
  second matching engine and never run it, which is what ADR 0070 rejected for pact-jvm.
- **Send each interaction as a V4 pact's JSON, in one call.** The facade would be smaller. But it would
  add a call to `add-pact-interaction`'s vocabulary that does what the existing calls already do, and
  the kernel's tests replay those calls against the pacts today's libraries write.
- **Call the package `pact_consumer`.** A suite would not need `package =`. But two packages of one name
  in a dependency graph cannot be told apart, and a name on crates.io is pact-reference's. The
  library's name gives a suite the same source without it.

## Consequences

Easier: a pact_consumer suite moves by one line of its manifest. pact_consumer's own HTTP tests run on
the facade, and they change only where they read back the pact that is now a contract. No matching logic
enters the SDK: the facade builds data with pact_consumer's own code, and the engine converts it as
`upgrade` does.

Harder: the facade follows pact_consumer's builders as they change, and pact_models' 1.x as it moves.
pact_models builds Oniguruma from C, as it did for pact_consumer's users, so the facade needs a C
compiler where the SDK alone does not.

Committed to: the library name `pact_consumer`; `pact_janus::__facade`, which only the facades use;
sending hash maps' contents in name order.

Tripwire: if pact_models releases a 2.0, the facade moves with it in one release, and a suite pinned to
1.x stays on the facade's last release that used 1.x. If a pilot suite reads `status()` while its test
runs, decision 4 is revisited, with an engine operation that reports an armed variant's mismatches
without ending it.
