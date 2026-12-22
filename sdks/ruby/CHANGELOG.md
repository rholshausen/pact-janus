## 0.1.0 (2026-12-22)

The SDK runs janus-engine 0.9.1, where it ran 0.9.0: [its release](https://github.com/rholshausen/pact-janus/releases/tag/v0.9.1) says what changed.

### Features

#### The Ruby SDK is released, and fetches the engine it was released with

The Ruby SDK, the gem `pact_janus`, is released as a GitHub release of its own, tagged `ruby-sdk/v<version>`
(ADR 0141). A bundle depends on it through that tag:

```ruby
gem "pact_janus", git: "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"
```

It is not published to RubyGems. The release also carries `pact_janus-<version>.gem`, for a bundle that keeps
its gems in `vendor/cache`. Every file is in `SHA256SUMS` and has a build provenance attestation.

It needs Ruby 3.2 or later, and depends on no other gem. It covers consumer tests (`PactJanus::Janus`),
provider verification (`PactJanus::Verifier`) and recording a provider's shape (`PactJanus::ShapeRecorder`).
`pact_janus/rspec` and `pact_janus/minitest` finalise a suite's contract after its last test, and make each
variant a test of its own. It runs the `janus-engine` its pin names, which it fetches on first use and checks
against the pinned digest. `JANUS_ENGINE` names another engine, and `JANUS_ENGINE_MIRROR` a server to fetch it
from.
