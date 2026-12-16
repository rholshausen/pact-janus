---
engine: minor
---

# `interaction_contents` can set a plugin's contents up as pact_consumer does

In `consumer-session/add-pact-interaction`, `interaction_contents` takes `library: pact-rust`, beside
`pact-jvm` (ADR 0131). It sets the contents up as pact_consumer's builders do:

- An HTTP part takes the contents that name it, else those that name no part. Its `Content-Type` is the
  type the step names, and its configuration is kept under the part's name.
- An asynchronous message keeps the configuration of the contents it took, and no metadata rules.
- A synchronous message's responses take the request's generators.
- A type no plugin claims is set up as each pact_consumer builder's core does.

A library that sends no `library`, or `pact-jvm`, records what it did.
