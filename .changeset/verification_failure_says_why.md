---
typescript-sdk: patch
jvm-sdk: patch
rust-sdk: patch
ruby-sdk: patch
---

# A failed verification says why

The failure `verify` ends with gives the reason a run ended early: the engine's error, as when a broker has no pacts for
the provider, or the hook that aborted the run and what it said. It also gives a failed result's own error, a state
handler's say, and names the hook.
