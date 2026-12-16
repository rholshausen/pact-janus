## 0.1.0 (2026-12-16)

The SDK runs janus-engine 0.8.3, where it ran 0.8.2: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.8.3) says what changed.

### Features

#### The Rust SDK is released, and fetches the engine it was released with

The Rust SDK, `pact_janus`, is released as a GitHub release of its own, tagged `rust-sdk/v<version>`
(ADR 0128). A test crate depends on it through that tag:

```bash
cargo add --dev pact_janus --git https://github.com/rholshausen/pact-janus --tag rust-sdk/v<version>
```

It is not published to crates.io. The release also carries `pact_janus-<version>.crate`, the sources
`cargo package` wrote, for a build that vendors its dependencies. Every file is in `SHA256SUMS` and has a
build provenance attestation.

It covers consumer tests (`Janus`, `execute` and `execute_async`), provider verification (`Verifier`),
recording a provider's shape (`ShapeRecorder`), and a test file's tests sharing one `Janus`, finalised
after the last of them (`finalise_at_exit`). It runs the `janus-engine` its pin names, which it fetches
on first use and checks against the pinned digest. `JANUS_ENGINE` names another engine, and
`JANUS_ENGINE_MIRROR` names a server to fetch it from.
