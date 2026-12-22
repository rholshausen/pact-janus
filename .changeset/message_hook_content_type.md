---
engine: minor
typescript-sdk: patch
jvm-sdk: patch
rust-sdk: patch
ruby-sdk: patch
---

# A `produce-message` hook is told what type of message is expected

A hook's context has `interaction.pact-message.content-type`: the type a pact's message says its contents are, or a
contract's says its message is. A hook that has a message's octets and no type for them can label them with it.
Nothing changes for a hook that does not read it, and a message produced with no type is held to the same checks as
before. The SDKs' generated types for a hook's context name it.
