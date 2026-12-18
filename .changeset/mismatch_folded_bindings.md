---
typescript-sdk: patch
jvm-sdk: patch
rust-sdk: patch
---

# The protocol bindings carry a mismatch's `folded` count

The generated `Mismatch` type has `folded`, the number of checks under its path that found the same
value absent, which an engine with ADR 0134 reports. Nothing the SDK does changes.
