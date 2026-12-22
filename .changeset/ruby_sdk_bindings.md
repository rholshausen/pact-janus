---
engine: minor
---

# `janus-sdk-gates bindings` generates Ruby bindings

`janus-sdk-gates bindings generate` takes `--only ruby`. It writes the Ruby SDK's protocol bindings to
`lib/pact_janus/generated/` under `--sdk`, a file per schema set, from the same normalised schemas the other
bindings are generated from (ADR 0139). It needs no Ruby. Without `--only`, `generate` now writes all four
SDKs' bindings.

`sdks/bindings.json` names a `ruby` file for each set. A manifest that does not name one is refused.
