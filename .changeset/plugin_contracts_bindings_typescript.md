---
typescript-sdk: patch
---

# The generated bindings carry a contract's pact plugins

A contract gains `plugin-configurations` and its interactions gain `plugins`, and `upgrade/pact`'s options
gain `plugin-bridge` (ADR 0115). The bindings gain the optional members. Nothing an SDK does changes.
