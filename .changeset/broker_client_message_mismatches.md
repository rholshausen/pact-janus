---
engine: patch
---

# A message's published mismatches and a broker's refusal are reported correctly

When a verification result is published, a message mismatch's `identifier` is now the member under the
message (`$.id`), not `$$.message.body.id`. A metadata mismatch is now reported as attribute `metadata`.

A broker that refuses a request is now reported in its own words when its body is an array of messages
or a plain string, as pact_verifier reports it. Before, those words were dropped (ADR 0132).
