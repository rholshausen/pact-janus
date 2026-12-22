---
engine: patch
---

# The conformance suite has the pact gem's facade

`janus-spec.tar.gz` has four `facade` cases for `pact-ruby`, the Ruby SDK's port of the pact gem 2.x's HTTP
consumer API (ADR 0142), and `conformance/facades.json` names it. No other SDK runs them, and the engine is
unchanged.
