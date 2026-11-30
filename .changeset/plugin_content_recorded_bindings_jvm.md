---
jvm-sdk: patch
---

# The generated bindings carry a session's `plugin-bridge`

A consumer session's config gains `plugin-bridge`, and a pact step's known calls gain `using_plugin` and
`interaction_contents` (ADR 0115). The bindings gain them. Nothing the SDK does changes.
