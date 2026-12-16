# 0127 — A Rust suite is a test file's shared `Janus`, finalised when its process exits

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a4 (the Rust SDK's test-framework integration)
- **Evidence**: [ADR 0064](0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md);
  [ADR 0065](0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md);
  [ADR 0078](0078-run-a-test-framework-integrations-conformance-cases-in-a-project-of-their-own.md);
  [ADR 0126](0126-a-rust-verification-runs-on-a-thread-of-its-own-and-its-handlers-on-the-callers.md);
  `conformance/cases/framework/*.rs`, the three framework cases under `#[test]` and `#[tokio::test]`

## Context

The behavioural specification's `finalise` says the test-framework integration MUST run `finalise` after
a suite's last `execute`, including when an `execute` failed, and that a contract the engine withholds
fails the suite (ADR 0064). Every other integration has a hook for it: Jest's and Vitest's `afterAll`,
JUnit 5's extension, Spock's `@AutoCleanup`. `framework/withheld-contract-fails-the-suite` holds them to
it: one test fails, the other passes, no contract is written, and the file fails beyond its tests.

Rust's test harness, libtest, has none. Its tests are collected at compile time, run on threads of its
own, in parallel and in no order a test can see, and a filter may run any subset. A test cannot know it
is the last. Until S6.1a4 the style guide said to call `finalise` in a test, or to write a `Janus` per
test, whose contracts the engine merges (ADR 0065). Neither passes the case: a test that finalises may
run before another has executed, and with a `Janus` per test, the passing test writes a contract holding
its interaction while the failing one's is withheld: the suite's contract is written without the
interaction its failed test was about, as today's `pact_consumer` writes one per test.

A libtest process does end after its last test, passing or not: it returns from `main` when every test
passed and calls `process::exit(101)` when one failed. Both run the C runtime's exit hooks, `atexit`, on
Linux, macOS and Windows. A test target is one file, so the process is the file's suite.

## Decision

1. **A suite is a test file's tests, sharing one `Janus` in a `static`, which `finalise_at_exit`
   registers to be finalised when the process exits**:
   `static JANUS: LazyLock<Janus> = LazyLock::new(|| Janus::new(c, p).finalise_at_exit());`. The SDK
   registers one `atexit` hook, the first time, which finalises every `Janus` registered, in order, after
   libtest's last test. A test may still call `finalise` itself, and the hook then finds nothing to write.
2. **A `finalise` that fails at exit fails the run.** Its error, a withheld contract's naming each
   interaction and variant that was not verified, is written to standard error after libtest's summary,
   and the process ends with `_exit(101)`, libtest's own status for a failure, so `cargo test` reports the
   target failed. `_exit`, not `exit`, because calling `exit` from an exit hook is undefined. A panic in
   the hook is caught and reported the same way; nothing unwinds out of it.
3. **The hook is the crate's only `unsafe`**, two calls into `libc` (`atexit`, `_exit`), allowed in
   `src/exit.rs` alone; the crate otherwise denies `unsafe_code`. It is the thinness audit's
   `integration` layer, as the other SDKs' framework integrations are.
4. **A variant runs inside the test that called `execute`**, as under Jest from CommonJS: libtest
   registers no test at run time, so `framework/test-per-variant` has no Rust subject.
5. **The frameworks are `libtest` (`#[test]`) and `tokio` (`#[tokio::test]`)** in
   `conformance/frameworks.json`, each subject a `.rs` test file (`_tokio.rs` for tokio). The driver
   writes each into a crate of its own beside the SDK's target directory, depending on the SDK by path
   with its lockfile, and runs `cargo test --test <file> -- --show-output` there, the crate's directory
   the tests' working directory as it is for a user's. A test's outcome is its `test <name> ... ok` line
   and a failed one's message its section of the output; the suite's failure is what the run wrote to
   standard error that is not cargo's own. `--show-output` is what a user passes to see a passing test's
   output, the provider case's report. The subjects serve their provider with axum and call the mock
   with ureq (`#[test]`) or reqwest (`#[tokio::test]`), dev-dependencies of the SDK so they are in its
   lockfile.
6. **Tests that start together open one engine, session and mock.** Opening them is serialised on the
   `Janus`: before, two tests could each create a session, and one test's interactions went to a session
   `finalise` never ended. The tokio consumer subject, whose two tests start at once, found it.

## Alternatives considered

- **Count tests, and finalise in the last.** A test cannot know how many of a file's tests will run
  under a filter, and parallel tests make "no test running now" no evidence that none will.
- **A procedural macro wrapping a file's tests** (`#[pact_janus::suite] mod tests { .. }`), counting
  them at compile time. A filter still runs fewer, so it needs the exit hook anyway, and it would be a
  second crate and a wrapper around every test for what the hook alone does.
- **A custom harness** (`harness = false`, libtest-mimic), which could register a test per variant and an
  after-all step. Users would write tests unlike every other Rust test, and the plan's frameworks are
  `#[test]` and `#[tokio::test]`.
- **`ctor`'s `#[dtor]`**, a destructor the linker runs at exit. It is `atexit` on most targets, through
  another dependency, and runs whether or not a `Janus` was used.
- **Finalise when the last reference is dropped.** A `static` is never dropped, and a `Janus` per test is
  the merging this ADR rejects.

## Consequences

- `framework/consumer-suite`, `framework/withheld-contract-fails-the-suite` and
  `framework/provider-verifies-in-a-test` pass under `#[test]` and `#[tokio::test]`, and the consumer
  suite's contract is the same bytes the TypeScript and JVM SDKs write.
- cargo-nextest runs each test in a process of its own, so there each test is a suite: its own session,
  finalised at its exit, its contract merged into the file by the engine (ADR 0065). A failed test
  withholds only its own interactions there. The style guide says so.
- A run that fails at exit prints its reason after libtest's summary, not under a test's name: libtest
  has no place for a suite's own failure, and `cargo test` names the target that failed.
- Tripwire: a Rust release, or a harness libtest gives way to, that runs code after a process's last
  test without exit hooks, or one that registers tests at run time; the second would let a variant be a
  test of its own, as under JUnit 5 (`framework/test-per-variant`).
