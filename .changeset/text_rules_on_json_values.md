---
engine: patch
---

# A v1–v4 rule about text passes the JSON values today's verifier passes

`janus verify` applies a pact's `regex`, `include`, `date`, `time` and `timestamp` rules to a value that is not text
as today's verifier does: to its JSON text. A `regex` of `.*` passes `null`, and a `date` of `yyyy` the number 2026, where
each failed as `Expected a string but got …`. A contract still requires text there, and `janus upgrade` reports a rule
that admitted more as `rule-narrowed`.
