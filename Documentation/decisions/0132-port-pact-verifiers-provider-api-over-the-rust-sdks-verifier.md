# 0132 — Port pact_verifier's provider API over the Rust SDK's `Verifier`

- **Status**: accepted
- **Date**: 2026-12-17
- **Plan tasks**: S6.1a6d
- **Evidence**: pact-reference at `e441f98c` (pact_verifier 1.5.0): its provider API (`rust/pact_verifier/src/lib.rs`,
  `callback_executors.rs`, `verification_result.rs`, `pact_broker.rs`, `selectors.rs`), and its tests
  (`tests/tests.rs`), which run on the facade (`sdks/rust/verifier/tests/tests.rs`);
  [ADR 0129](0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md),
  [ADR 0055](0055-verify-a-provider-in-a-test-through-the-run-with-handlers-as-loopback-hooks.md),
  [ADR 0056](0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md),
  [ADR 0126](0126-a-rust-verification-runs-on-a-thread-of-its-own-and-its-handlers-on-the-callers.md),
  [ADR 0053](0053-take-todays-verifier-options-where-they-mean-what-they-did.md)

## Context

S6.1a6d is the last part of the Rust SDK's compatibility facade: pact-reference's `pact_verifier`, the
provider side, over the engine. ADR 0129 decided the consumer side's shape. The facade is a crate whose
library has the original's name, it depends on `pact_models` and on no matching engine, and the SDK
lends it the engine through `pact_janus::__facade`. It also reserved the name `pact_janus_verifier` for
this part.

pact_verifier's provider API is one function, `verify_provider_async`. It takes a `ProviderInfo`, pact
sources, a filter, consumer names, `VerificationOptions`, `PublishOptions`, a `ProviderStateExecutor`
and metrics data, and returns a `VerificationExecutionResult`. Its arguments are what `janus verify`'s
options already spell (ADR 0053): the pact sources are `inline`, `urls` and `broker` sources, and the
options are the run's `filter`, `publish` and `stop-on-first-failure` and the HTTP client options. The
executors are what the SDK's `Verifier` already serves as loopback hooks (ADR 0055, ADR 0126): state
handlers and a request filter. pact-js's facade (ADR 0056) was built the same way, over the TypeScript
SDK's `Verifier`.

Three things in pact_verifier have no counterpart.

- **Its mismatch type.** A `MismatchResult` carries `pact_matching::Mismatch` values, with the expected
  and actual interaction. The facade does not depend on pact_matching (ADR 0129 decision 2).
- **Its state change executor.** `HttpRequestProviderStateExecutor` sends today's state change requests
  itself, through its own HTTP client.
- **One option.** pact_verifier's `follow_redirects: false` lets a pact that records a redirect verify
  against it. The engine's HTTP client always followed redirects.

## Decision

1. **The facade is `pact_janus_verifier`, a crate of the Rust SDK's workspace, whose library is named
   `pact_verifier`.** As in ADR 0129 decision 1, a suite moves by renaming the dependency in its
   manifest. The facade is released with the SDK, at its version, and the release check depends on it
   as a user does. It ports pact_verifier's types with their names and docs: `ProviderInfo`,
   `ProviderTransport`, `PactSource`, `FilterInfo`, `VerificationOptions`, `PublishOptions`,
   `ConsumerVersionSelector`, the result types and the executor traits. It depends on `pact_models`,
   `reqwest` (the type `ProviderStateExecutor::call` names) and the SDK, and not on `pact_matching`,
   `pact_mock_server` or the plugin driver.
2. **One call is one run of the SDK's `Verifier`.** The facade writes the call's arguments as
   `verification/verify`'s source, target and options, as `janus verify` writes its flags. It reads the
   run's results back into `VerificationExecutionResult`. It decides no verdict: an interaction's status
   and the run's come from the engine, and the run's report is printed as the SDK prints it (ADR 0059).
   The `__facade` module gains four functions, which only a facade uses, and the thinness audit counts
   them in the facade layer:
   - `verifier`: a verifier whose source is given whole.
   - `hook`: a hook entry with a `run` of its own.
   - `binding`: a transport binding after the HTTP one.
   - `every_state`: one state handler for every provider state.

   The `Verifier` itself gains one crate-private amendment to its request, which the first three
   functions use.
3. **Pact sources map one kind to a run.**
   - `File`, `Dir` and `String` are read by the facade and sent `inline`. A directory's `.json` files
     are read in name order.
   - `URL` and `WebhookCallbackUrl` are a `urls` source. All URLs share its one set of credentials, so
     URLs with different credentials are refused.
   - `BrokerUrl` and `BrokerWithDynamicConfiguration` are a `broker` source. A run takes one broker,
     with `require-pacts: false` for `no_pacts_is_error: false` and `broker_request_retries` as its
     client's `retries`.

   Sources of more than one kind, or two brokers, are an `Err`: a run has one source, as the other
   facades have it. Results are published only for pacts fetched from a broker or by URL, as today.
4. **The executors are hooks.**
   - **A `ProviderStateExecutor`** is called through one loopback `state-setup` handler for every
     state, and at `state-teardown` when its `teardown()` says so. An `Err` fails the interaction, and
     the values it returns are the provider-state values generators read (ADR 0034).
   - **An `HttpRequestProviderStateExecutor`** is recognised through a hidden method of the trait. It
     is not called: it becomes the `state-change-url` hook `janus verify -s` writes, with today's body
     or query format, teardown and retries. The engine sends the requests, so the facade has no HTTP
     client of its own.
   - **A `RequestFilterExecutor`** is a request filter that may change the request's method, path,
     query and headers, given and returning an `HttpRequest`. It cannot change the body, which is
     octets the engine has already encoded.
   - **The `produce-message` hook** `janus verify` writes is always added (ADR 0046), so a message is
     asked of the provider as today. A transport other than HTTP is bound `optional` (ADR 0111).
5. **A mismatch is the engine's.** `MismatchResult::Mismatches` carries `pact_verifier::Mismatch`
   values: a path, a message and the action that found it, as the engine reports them, with no
   expected and actual interaction. This is the one type whose shape differs from pact_verifier's. An
   interaction's result is described as pact_verifier describes it ("Verifying a pact between C and P
   Given s - d"), with the variant when it is not `base`. Each failure is in `errors`, or in
   `pending_errors` when the broker said its pact is pending. A run the engine ended before verifying
   anything, such as one a broker refused, has `result: false` and its error under `Failed to load
   pact`.
6. **The HTTP client options take `follow-redirects`** (component-interfaces spec §5.6). The default
   is `true`, today's behaviour. With `false`, the client answers with the redirect itself, as
   pact_verifier's `follow_redirects: false` does. The facade sets it, and nothing else changes.
7. **Some of pact_verifier's API is refused or has no effect**, each by name:
   - `run_last_failed_only` is refused, because the engine keeps no record of a previous run.
   - An `InteractionId` or `InteractionKey` filter is refused. An interaction is filtered by its
     description, matched whole.
   - `coloured_output` and `metrics_data` are accepted and have no effect.
   - pact_verifier's broker client functions, `provider_client` and the output helpers are not
     provided.
8. **pact_verifier's own tests run on it**, changed where they pinned what is now the engine's. Each
   change is marked `Janus:`:
   - The engine POSTs to the pacts-for-verification link without GETting it first, so the mock
     broker's GET interactions are gone.
   - Results are published by `Pact Janus`.
   - A response's mismatches are in plan order, the header before the body.
   - A message pact's body has a type matcher where the provider's answer varies.
   - Two tests' mocks named one interaction alike and merged into one contract, so one is renamed.

   Running them found two bugs in the engine's broker client, both fixed:
   - A message's mismatches were published under `$$.message.body`.
   - A refusal whose body is only the broker's messages, as an array or a string, lost those words
     (pact_verifier's issue #351).
9. **Its conformance cases are the `pact-rust` facade's**, its verdicts the "pact_verifier (Rust)"
   section of `provider-test-migration.md`. Two cases, `facade/pact-rust-verify-provider` and
   `facade/pact-rust-verify-broker`, cover its `kept` rows. Their providers and brokers are
   pact_consumer mock servers, as in pact_verifier's own tests.

## Alternatives considered

- **Depend on pact_verifier for its types**, and only replace `verify_provider_async`. The types would
  match exactly, `pact_matching::Mismatch` included. But pact_verifier depends on pact_matching, its
  own broker client and the plugin driver, so a suite would build a second verifier and never run it.
  ADR 0129 rejected the same for pact_consumer.
- **Port `pact_matching::Mismatch` and fill its expected and actual values.** The engine reports where a
  mismatch is and what it says, not the two values in pact_matching's form. Rebuilding them would
  reach into the plan for matching detail, which a facade must not carry (the thinness rule). A test
  that matches on a mismatch's variant changes, and is the "adapted" row in the migration note.
- **Let `HttpRequestProviderStateExecutor` send its requests from the facade.** It would be
  pact_verifier's code unchanged. But the facade would carry a second HTTP client, with its own TLS
  and proxy configuration, beside the engine's. `janus verify -s` already writes this hook, so
  pact_verifier's executor and today's CLI flag behave the same.
- **Refuse `follow_redirects: false`.** The facade would need no engine change. But pact_verifier's own
  tests rely on it, and a provider that answers a redirect is a contract a consumer can record. A
  client option was a one-line change in the one HTTP client (ADR 0035).
- **Verify each source kind in a run of its own** and merge the results. Files beside a broker would
  work. But publishing, `stop-on-first-failure` and the report are per run, and merging two runs'
  results is orchestration the thinness rule keeps out of an SDK. The other facades refuse it too.

## Consequences

Easier: a pact_verifier suite moves by one line of its manifest, and pact_verifier's own tests show
which of its assertions still hold. A state change URL behaves the same from the facade and from
`janus verify -s`. A pact recording a redirect verifies from either too.

Harder: a test that inspects `pact_matching::Mismatch` values changes to read the engine's path and
message. The facade follows pact_verifier's API as it changes.

Committed to: the library name `pact_verifier`; `HttpRequestProviderStateExecutor` recognised through
a hidden method of the trait; the `follow-redirects` client option; `__facade`'s four verifier
functions.

Tripwire: if a pilot suite needs a mismatch's expected and actual values, the engine's mismatch gains
them, as optional members every SDK can read, not the facade alone. If one mixes source kinds in a run,
`verification/verify` gains several sources, not the facade.
