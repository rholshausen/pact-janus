# 0125 — A conformance report names the primitives its SDK does not implement, and a Rust subject's tests compile one by one

- **Status**: accepted
- **Date**: 2026-12-15
- **Plan tasks**: S6.1a2 (the Rust SDK's consumer side)
- **Evidence**: [ADR 0017](0017-sdk-conformance-is-suite-passing-not-prose-matching.md);
  [ADR 0076](0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md)
  decisions 1 and 5; [ADR 0124](0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md);
  `sdks/rust/tests/conformance/`, which runs 79 of the corpus's cases in Rust

## Context

S6.1a2 builds the Rust SDK's consumer side, and S6.1a3 its provider side. S6.1a2's exit is every case
that is not a facade's, a framework's or the provider side's passing in Rust, and CI should hold it to
that from the day it lands, not from the day the provider side does. `tools/conformance`'s `check` held a
report to every case that is not a facade's or a framework's, so a report from an SDK built a side at a
time could not pass it. ADR 0017 already says what conformant means for such an SDK: every primitive it
implements passes every case naming it. The checker did not know which primitives a report's SDK
implements.

Nine primitives are the provider side's (`verifier`, `state-handler`, `request-filter`,
`message-producer`, `verify`, `shape-recorder`, `observe`, `observe-message`, `finish-recording`). Every
case in the provider category covers one, and so do the four live cases that verify or record a
provider. No case covers both sides, so leaving those primitives out leaves out exactly those 35 cases.

Two cases have subjects (ADR 0076 decision 5), and a driver fails a case with subjects when its language
has none. `translation/regex-flags-refused` expects a call given a compiled pattern with flags to fail,
saying so, and one given text to pass. Rust has no compiled-pattern type whose flags can be read back, so
the Rust SDK's `regex` takes a pattern only as text, through a sealed `Pattern` trait, and a
`regex::Regex` passed to it is a compile error whose note names flags. Content in a header, a header list
in a body and a float in a header are refused the same way. A refusal that is a type error cannot be a
test that runs and fails: if the subject's two tests were compiled together, the file would not compile
and neither would run.

## Decision

1. **A report may name, as `sdk.not-implemented`, the primitives its SDK does not implement**, by the
   ids `behavioural-spec.json` gives them. `check` does not hold it to a case that covers any of them,
   and holds it to every other. It prints how many cases each report left out that way and for which
   primitives, and refuses a name that is no primitive, since a misspelling would otherwise excuse a
   report from nothing it meant to and leave the reader thinking it had. It is for an SDK being built
   a side at a time. An SDK that graduates names none: S6.1a3 empties the Rust SDK's list, and its exit
   is that the list is empty.
2. **A Rust subject is a test file whose `#[test]` functions are its tests**, named as the case names
   them in snake case. The driver parses it (`syn`) and writes each test, with every item of the file
   that is not a test, as a test target of its own in a scratch crate depending on the SDK by path,
   built offline with the SDK's own lockfile and `--keep-going`. A target that does not compile is a test
   that failed, and its message is what the compiler said, `#[diagnostic::on_unimplemented]` note
   included. One that compiled runs in a process of its own, as a user's test does under `cargo test`,
   with `JANUS_ENGINE` set and no `RUST_LOG`.
3. **The case schema admits `.rs` subjects.** The two cases with subjects have one each:
   `regex_flags_refused.rs` and `exchange_events_logged.rs`, which installs a `tracing-subscriber` and
   finds the SDK's line for the rejected request in what the test printed.
4. **A translation case the Rust driver cannot spell is refused.** Where a case's expectation is
   `refused` and the Rust spelling of its chain does not type-check (Content in a header, a float as a
   header's value), the driver has no call to make, and reports the chain refused. Each such refusal is
   held by a `compile_fail` doctest in the SDK beside the type that makes it, so the refusal is tested in
   Rust even where the case cannot run it.

## Alternatives considered

- **Mark the provider cases skipped in the report.** `check` would have to trust a skip it cannot tell
  from a failure, and a skip says nothing about why. Naming primitives says why, in the specification's
  own words, and the checker decides which cases follow from it.
- **Let `check` take a list of cases to excuse on its command line.** The excuse would live in CI's YAML
  instead of beside the SDK that needs it, and nothing would tie it to primitives.
- **Spell `regex-flags-refused` as a runtime refusal**, a `regex(&Regex)` that panics. It is what the
  TypeScript and JVM SDKs do, because their pattern types carry flags at run time. Rust's type system can
  refuse it before the test runs, which is where a Rust user expects it, and a test the compiler refuses
  is still a failure the case can read.
- **Compile a subject's tests together, and give a refusing test a `compile_fail` doctest instead.**
  The case could not tell that `pattern_with_flags` failed for the reason it expects: a doctest passes on
  any compile error.

## Consequences

- The Rust SDK is checked by CI from S6.1a2, against 79 cases, and its live contracts are compared byte
  for byte with the other SDKs'.
- A subject's tests take seconds to build the first time, and the scratch crate lives in the SDK's own
  target directory, so later runs build only what changed.
- A Rust subject depends only on what the scratch crate's manifest names. A subject needing another
  crate adds it there, and to the SDK's lockfile as a dev-dependency, so the offline build finds it.
- Tripwire: an SDK whose `not-implemented` list outlives the plan item that was to empty it. The list is
  printed on every `check`, so it is visible; if it stays, the decision is whether that primitive belongs
  in the SDK at all, and that is the behavioural specification's question.
