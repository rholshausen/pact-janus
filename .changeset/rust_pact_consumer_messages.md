---
rust-sdk: minor
---

# pact_consumer's messages run on the engine through the `pact_janus_consumer` facade

The facade has pact_consumer's message builders: `PactBuilder::new_v3_message`, `message_interaction`,
`synchronous_message_interaction` (on `PactBuilderAsync` too), and the iterators `messages()`,
`v3_messages()` and `synchronous_messages()` (ADR 0130). Each iterator hands the test every message of
its kind as the engine serves it, with each generator's value filled. Dropping it reports each message's
verdict and writes the contract.

Two things differ from pact_consumer:

- A message the test never took from the iterator fails the test, and no contract is written.
- An asynchronous and a synchronous message between one consumer and provider must not share both a
  description and provider states: the second test to write the contract fails with `contract-conflict`.

A synchronous message's metadata, and its responses after the first, are not recorded.
`Documentation/consumer-test-migration.md` gives every spelling's verdict.
