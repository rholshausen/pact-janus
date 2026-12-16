---
engine: patch
---

# The framework cases run under Rust's `#[test]` and `#[tokio::test]`

`conformance/frameworks.json` names two Rust frameworks, `libtest` and `tokio`, and the three framework
cases that are not one framework's alone (`framework/consumer-suite`,
`framework/withheld-contract-fails-the-suite` and `framework/provider-verifies-in-a-test`) have a `.rs`
subject for each (ADR 0127). An SDK that runs the corpus and is not written in Rust runs the same cases as
before. `janus-spec.tar.gz` carries the new files.
