---
rust-sdk: patch
---

# pact_janus_verifier's documentation points to the SDK's in-process message producer

The facade, like pact_verifier, asks for a message over HTTP. Its crate documentation now shows the
Rust SDK's own `pact_janus::Verifier::message` and `ProducedMessage`, which produce a message in the
test with no HTTP endpoint. Nothing else changed.
