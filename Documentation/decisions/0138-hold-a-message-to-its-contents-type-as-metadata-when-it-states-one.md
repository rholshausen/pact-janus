# 0138 — Hold a message to its contents' type as metadata, when it states one

- **Status**: accepted; extends [ADR 0056](0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md)
  decision 1 and [ADR 0067](0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)
  decision 3
- **Date**: 2026-12-22
- **Plan tasks**: S1.43 (the legacy compiler and `janus upgrade`); found by S1.42
- **Evidence**: `pact_models` 1.3.18's `AsynchronousMessage::as_message`; `pact_matching`'s `match_message`
  and `match_message_metadata`; `pact_verifier` 1.5.0's `extract_metadata`; S1.1's
  `messages/contents-type-as-metadata` fixture

## Context

Today's verifier compares an asynchronous message as a v3 one. Converting a v4 message copies the type its
contents name into its metadata, as `contentType`, when the metadata has no member of that exact name. The
metadata is then compared key by key, so the type is compared twice: with the contents, as a type, and as
metadata, as a header is or by the pact's rule for it. What a provider produced always has a `contentType`:
the reply's `Content-Type`, or an empty string, with the `Pact-Message-Metadata` header over it.

`janus verify` made the first comparison only. S1.42 found it with a text message. The fixture shows that it
is every v4 asynchronous message: an unlabelled JSON reply fails today and passed here, and so did
`application/xml` for `text/xml`. A v3 message is not converted, and a synchronous message's response is
compared as it is, so neither has a copied type.

Two readers of a message do not have what today's verifier has. A producer in a test may give no type, and
ADR 0056 does not hold it to one. A contract reads a message's type from its label, its metadata or its
contents (ADR 0067), and does not know that a v1–v4 pact would have copied one.

## Decision

1. **The legacy compiler expects the copied type as the metadata's `contentType`**, compared as any the pact
   names is: by the pact's rule for it, else with `legacy:header-value`. It is copied from a v4 asynchronous
   message alone, and only when the metadata has no `contentType`.
2. **It is compared only when the message states a type.** A verification captures a `contentType` the
   message's own metadata has at `$.message.stated-type`, an empty one included, and the comparison is under
   a `flow:if` on its being there. A `pact-message` reply always states one, as today. A producer in a test
   that gives none is held to its contents' type alone.
3. **A contract is left to read a message's type as ADR 0067 has it.** An unlabelled message whose contents
   are detected as the contract's type passes, where its pact fails. `body-type-on-metadata` says so.
4. **A contract from a message with no copied type admits an empty one**, when the pact's own contents would
   be detected as their type. That is a v3 message or a synchronous one. The pattern refused the empty type
   an unlabelled text reply states, which the pact passes.
5. **A metadata rule on a `contentType` the metadata does not name is reported** as `rule-unmapped`. Today's
   verifier applies it to the copied type; the contract has its pattern there.

## Alternatives considered

- **Add the type to the pact's metadata when it is read.** One change, and it reaches the contract, its
  evidence and the message a consumer's test is handed, none of which today's libraries add it to.
- **Compare it whatever the message states.** A producer in a test that gives no type is read as having the
  one its contents are detected as, so XML would fail for `text/xml`, with nothing the author wrote at fault.
- **Require the stated type in the contract too**, by not detecting one when the metadata's is empty. It
  would fail a native contract's unlabelled JSON message, which ADR 0067 decided to pass, for the sake of a
  comparison that is a side effect of how today's verifier converts a message.

## Consequences

- A provider that answers for a v4 asynchronous message with no `Content-Type` now fails `janus verify`, as
  it fails today. The remedy is the label, or a `contentType` in `Pact-Message-Metadata`.
- An SDK's message producers are unaffected unless they state a type, and one they state is compared as
  written.
- A contract passes some messages its pact fails: one that states no type, one whose type is spelled
  otherwise, and one whose metadata states another type than its label. They are in
  `corpora/verifier/upgrade-disagreements.json`.
- **Tripwire**: a pilot whose contract passes an unlabelled message that its consumer then cannot read.
