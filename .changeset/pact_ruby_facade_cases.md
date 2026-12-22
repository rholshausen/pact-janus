---
engine: patch
---

# The conformance suite has the pact gem's facade

`janus-spec.tar.gz` has eight `facade` cases for `pact-ruby`, the Ruby SDK's port of the pact gem 2.x's consumer
and provider APIs (ADR 0142, ADR 0143), and `conformance/facades.json` names it. No other SDK runs them, and the engine is
unchanged.
