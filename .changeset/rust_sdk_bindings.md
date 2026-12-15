---
engine: minor
---

# `janus-sdk-gates bindings` generates Rust bindings

`janus-sdk-gates bindings generate` takes `--only rust`. It writes the Rust SDK's protocol bindings to
`src/generated/` under `--sdk`, a module per schema set, from the same normalised schemas the TypeScript
and JVM bindings are generated from (ADR 0124). The generator, typify, is linked into the binary, so
nothing else needs installing. Without `--only`, `generate` now writes all three SDKs' bindings.

`sdks/bindings.json` names a `rust` module for each set. A manifest that does not name one is refused.

A generated Rust type keeps the members its schema does not name in a flattened `extra` map, so a
document read and written back is unchanged.
