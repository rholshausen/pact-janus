---
engine: minor
---

# The HTTP client options take `follow-redirects`

`follow-redirects: false` in the HTTP client options makes the client answer with a redirect itself
instead of following it. A pact that records a `302` then verifies against the provider's `302`. The
default is `true`, as before. pact_verifier's facade sets it for `follow_redirects: false` (ADR 0132).
