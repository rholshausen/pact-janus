# 0130 — Hand pact_consumer's messages to the test as the engine serves them

- **Status**: accepted
- **Date**: 2026-12-16
- **Plan tasks**: S6.1a6b (pact_consumer's messages)
- **Evidence**: pact-reference at `e441f98c` (pact_consumer 1.4.11): `src/builders/message_builder.rs`,
  `sync_message_builder.rs`, `message_iter.rs` and `tests/messages.rs`, which runs on the facade
  (`sdks/rust/consumer/tests/messages.rs`); the `facade/pact-rust-messages` conformance case;
  `janus upgrade` of a V4 pact whose message names no `contentType` in its metadata;
  [ADR 0064](0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md),
  [ADR 0067](0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md),
  [ADR 0129](0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)

## Context

pact_consumer builds a message with `message_interaction` or `synchronous_message_interaction`, and
hands it to the test through an iterator: `messages()`, `v3_messages()` or `synchronous_messages()`. The
iterator applies the message's generators in consumer mode, yields each message as a `pact_models`
value, and writes the whole pact when it is dropped, unless the thread is panicking. Nothing starts a
mock. The test processes each message with its own handler and asserts on the result.

ADR 0129 ported the HTTP half over an engine session, and the messages are the same kind of port. The
engine's `serve-variant` for a message that no transport delivers answers its parts, the message for
the test to process (ADR 0067), with each generator's value filled. Three details are open.

First, a test can stop iterating early, and pact_consumer then writes every message anyway. Second, the
FFI's body calls put a message's type into its metadata as `contentType`, but pact_consumer's
`json_body` does not. `janus upgrade` of pact_consumer's pact holds a missing `contentType` to the
body's type only when the provider sends one, as v1–v4 do. Built through the FFI's calls, the contract
would require it. Third, pact_consumer's own tests give an asynchronous and a synchronous message one
description between one consumer and provider. pact_models keeps them apart by kind, but a contract
identifies an interaction by its description and states alone (contract-file spec §4.2).

## Decision

1. **A message is handed to the test as the engine serves it.** Each iterator opens an engine session,
   adds the messages of its kind as `add-pact-interaction` calls and arms each one's variant. It yields
   the `pact_models` message the builder built, with the contents and metadata `serve-variant` answered
   in place of the builder's. A generator's value is the engine's, not `pact_matching`'s, so the facade
   needs no matching engine of its own. A synchronous message has its request and its first response,
   which is the one a contract records (ADR 0067). When a message has more responses, the test prints
   that they are not recorded.
2. **Dropping the iterator reports each message's verdict.** A message the test took passes, unless the
   thread is panicking, and then fails. A message the test never took fails, and the drop panics
   naming it, as the mock server names an interaction never called. Then the engine writes the
   contract, which it withholds when any message failed (ADR 0064). pact_consumer wrote a pact with
   every message, taken or not. Here, a message no test processed is not recorded as tested.
3. **On a message, `with_binary_body`'s `content_type_header: false` keeps the body's type out of the
   metadata.** For an HTTP part the argument already types a body without adding a `Content-Type`
   header, and a message's metadata `contentType` is that header's counterpart. The default stays
   `true`, so the FFI's libraries, pact-js among them, are unchanged. The facade sends `false`, and the
   metadata has the `contentType` the builder gave it, as `body` gives one. So its contract holds a
   message's type as `janus upgrade` holds pact_consumer's (engine-protocol spec §8.2).
4. **A contract's identity is unchanged.** An asynchronous and a synchronous message with one
   description and the same states conflict when two tests merge them into one file, whatever
   pact_models makes of them. The port of pact_consumer's tests renames one of its two "hello message"s,
   and the migration note tells a suite to describe them apart.
5. **The FFI's limits on a synchronous message stay.** It sets no metadata on a synchronous message,
   so `request_metadata` and a response's metadata are not recorded, as for pact-js. The migration note
   marks them `dropped`.

## Alternatives considered

- **Report a message the test never took as passed**, as pact_consumer writes it. Iterating stays
  free, but a message no handler processed would be recorded as tested, which ADR 0064 decided an
  engine does not do.
- **Apply the generators in the facade** and hand the test the builder's message. The facade would
  need pact_matching's generators, which ADR 0129 decision 2 kept out, and the value would not be one
  the engine fills.
- **Leave the metadata as the FFI writes it.** The engine would not change. But a provider whose
  message carries no `contentType`, which pact_consumer's pact admits, would fail the facade's
  contract, so a suite that moved would fail verification it passed before.
- **Make the kind part of a contract's identity.** pact_consumer's tests would run unchanged. But
  identity is what waivers and filters name (contract-file spec §4.2), and ADR 0065's merge joins on
  it. Changing it for one library's tests would be a format change, decided in a superseding ADR if
  pilots ask.

## Consequences

Easier: pact_consumer's message tests run on the facade with one description changed. The message a
test processes is the engine's, so a generator's value comes from the engine for messages as for the
mock's replies.

Harder: a test that stops iterating early now fails, and a suite reusing one description across
message kinds must rename one.

Committed to: `content_type_header`'s meaning on a message (engine-protocol spec §8.2).

Tripwire: if pilot suites take a message selectively from the iterator, decision 2 is revisited with
an explicit way to leave a message out. If they rely on a synchronous message's metadata, the engine
grows a call that sets it.
