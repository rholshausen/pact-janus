---
typescript-sdk: patch
jvm-sdk: patch
rust-sdk: patch
---

# A body too deep for the engine fails the test

A body nested deeper than the engine reads, about 60 objects, fails its test with the engine's `malformed-frame` error.
With the TypeScript and Rust SDKs the test waited for ever, and with the JVM SDK it failed with a `JanusEmbeddingException`,
where it is now the `JanusEngineException` any other engine error is.
