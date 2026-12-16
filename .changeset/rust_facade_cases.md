---
engine: patch
---

# The conformance suite has cases for pact_consumer's facade

`conformance/facades.json` names a third facade, `pact-rust`, shipped by the Rust SDK, and three facade
cases (`facade/pact-rust-builders`, `facade/pact-rust-patterns` and `facade/pact-rust-mock-server`) have
a `.rs` subject each (ADR 0129). An SDK that is not written in Rust runs the same cases as before.
`janus-spec.tar.gz` carries the new files.
