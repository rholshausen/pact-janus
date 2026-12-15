# 0126 — A Rust verification runs on a thread of its own, and its handlers on the caller's

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a3 (the Rust SDK's provider side)
- **Evidence**: [ADR 0055](0055-verify-a-provider-in-a-test-through-the-run-with-handlers-as-loopback-hooks.md)
  decisions 1–3; [ADR 0056](0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md);
  [ADR 0086](0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md);
  [ADR 0124](0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md);
  [ADR 0125](0125-a-conformance-report-names-the-primitives-its-sdk-does-not-implement-and-a-rust-subjects-tests-compile-one-by-one.md);
  `sdks/rust/tests/provider.rs`, and the 34 `provider` and `live` cases the Rust driver now runs

## Context

S6.1a3 gives the Rust SDK the provider side: a `Verifier`, whose state handlers, request filters and
message producers are loopback `http` hooks (ADR 0055, ADR 0056), and a `ShapeRecorder` (ADR 0086). The
plan left it one question: how an async state handler runs on the SDK's loopback thread.

The consumer side blocks (ADR 0124 decision 1): each engine operation is a frame's round trip, and
`execute_async` awaits the test's closure on the test's own task. A verification is not like that. One
`verify` is the whole run, seconds or minutes long, and while it runs the engine calls back into the
test: it sends requests to the provider and POSTs hook contexts to the handlers. In Rust both of those
commonly live on the test's async runtime. A provider test under `#[tokio::test]` serves the provider
(axum, say) on that runtime, and a state handler inserts rows through a connection pool made on it.
With the default `current_thread` runtime, a `verify` that blocks the test's thread stops the provider
from answering, and the run hangs. A handler called on another thread cannot use the pool's futures
there either: they need the runtime's timers, which panic outside it.

The other SDKs do not meet this. TypeScript's handlers run on its one event loop; the JVM's on the
endpoint's threads, which block as freely as the test's.

## Decision

1. **The run is driven on a thread of its own.** `verify_async` reads the pacts, then starts a thread
   that starts the engine, loads the configuration, starts the loopback endpoint, sends
   `verification/verify` and polls the stream to its end, and stops the endpoint and the engine however
   it ends. Its result comes back through a waker, so the caller's runtime is never blocked while the
   run takes, and a provider served on it keeps answering.
2. **Each hook call is handed back to the caller, whose task runs the handler.** The endpoint's
   connection thread queues the call and waits for its answer. `verify_async` takes the next call, runs
   its handler, and answers it, one at a time, as the engine makes them: a synchronous handler is
   called, an async one awaited, on the task that awaits `verify_async`, so the runtime's timers and
   sockets work in it. A handler need be neither `Send` nor `'static`: it may borrow from the test, and a
   `Verifier` carries the lifetime of what its handlers borrow. A panic while one runs, or while its
   future is polled, is that handler's failure (`handler-failed`, "the handler panicked: …"), as a panic
   in `execute`'s closure fails its variant.
3. **`verify` is `verify_async` run on the caller's thread** by a minimal executor that parks the thread
   while nothing is ready. A test with no runtime calls it; its handlers, async ones included, run on the
   test's thread. An async handler that needs a runtime's context needs `verify_async`.
4. **`state_async` and `message_async`** declare async state handlers and producers, beside `state` and
   `message`; `state_with_teardown` and `state_async_with_teardown` add the teardown. Request filters are
   synchronous: they change a request they are handed, and no conformance id or user has asked for more.
5. **The endpoint is written on `std::net`.** The standard library has no HTTP server, and the engine is
   its only client: one HTTP/1.1 request per connection, its body by `content-length`, the answer closed
   after. The run's token is 128 bits from `getrandom`, which `ring` already brings in.
6. **What the provider side refuses, the type refuses where it can** (ADR 0125 decision 4).
   `Verifier::new` takes the provider's URL and one `Source` (`Source::pacts`, `broker` or `urls`), so
   no verifier names two, and `MessageObservation::described` is the only way to make one, so none lacks
   its description. `observe` with an operation it cannot describe, and `finish` with no source, panic at
   the call, as the consumer side's refusals do.
7. **A handler's return says what happened**, as an `execute` closure's does. `Handled` is `()`, an
   object (a `Map`, or a `Value` that is one), an `Option` of either, or a `Result` of any of them; an
   `Err` fails the handler with its text, unless it is a `StateUnsupported`, alone or boxed as
   `Box<dyn Error>`, which is `state-unsupported`. A producer returns a `ProducedMessage`, or a `Result`
   of one.
8. **The run's report is written with `println!`**, so the test harness keeps it with the test's own
   output: shown when the test fails, or with `--nocapture`. Because the harness keeps it from the test
   too, the conformance driver reads a case's `printed` from a run of that case in a process of its own.
9. **A recorder's source is the running test**, by default: the thread libtest names after the test it
   runs, under the test target's name (`orders::records_an_order`). Rust's test harness has no hook after
   a file's tests, so a recorder is made and finished in one test, and a source per test is the one that
   is right without one. A recorder made on a thread that is not a test's has none, and `finish` refuses
   it. Its evidence goes to `janus/evidence` in the build's target directory, found from the test
   executable as the directory Cargo tagged with `CACHEDIR.TAG`, so `cargo clean` clears it.

## Alternatives considered

- **Call handlers on the endpoint's threads**, as the JVM SDK does. Handlers would need `Send + Sync +
  'static`, and an async one would have to be driven there, outside the test's runtime, where a tokio
  pool's futures panic. A test could capture a `Handle` and `block_on` in each handler; it is what every
  async user would have to write.
- **Drive an async handler with an executor on the loopback thread.** The same panic, for any future
  that waits on a timer, which a connection pool's do.
- **Depend on tokio**, spawning the run with `spawn_blocking` and handlers with `spawn`. It would tie the
  SDK to one runtime, and `spawn` needs `Send + 'static` again. Handing calls to the caller's task needs
  no runtime at all.
- **Refuse async handlers under `verify`.** A future that needs no runtime runs fine on the test's
  thread, and the refusal would be one more rule.
- **Write the report to the process's standard output directly**, past the harness. A passing test's
  report would print on every `cargo test`, which Rust users do not expect of a passing test; pact-js
  prints it because Jest shows a passing test's output.

## Consequences

- A provider test under `#[tokio::test]` serves its provider on the test's runtime and awaits
  `verify_async`; `sdks/rust/tests/provider.rs` does, with a state handler that sleeps on a tokio timer
  and is not `Send`.
- The handlers run one at a time, in the order the engine calls them, which is the engine's order
  anyway (lifecycle-hooks spec §3.7). A handler that never returns holds the run until the engine's
  deadline for the hook ends that call.
- A `verify_async` dropped before it ends leaves its thread to finish the run, answering each later hook
  call as unavailable (503), and then ends the engine.
- The Rust SDK's idiomatic budget is raised to 3100 code lines and its loopback layer budgeted at 180,
  for a provider side the size of the JVM SDK's (2902 idiomatic) and an endpoint on `std::net`.
- Tripwire: a user whose handlers must run concurrently, as a provider whose state setup calls back into
  a running verification might. Handing calls back would then need a set of running handler futures
  rather than one at a time.
