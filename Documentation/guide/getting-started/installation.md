# Installation

Pact Janus is released on [GitHub](https://github.com/rholshausen/pact-janus/releases), not yet on npm,
Maven Central, crates.io or RubyGems. There are five kinds of release, each with its own version:

| Release | Tag | What it holds |
|---|---|---|
| The engine and CLI | `v<version>` | `janus` (the CLI), `janus-engine` (what the SDKs run), `janus-plugin-bridge`, for five platforms |
| TypeScript SDK | `typescript-sdk/v<version>` | `pact-janus-<version>.tgz` |
| JVM SDK | `jvm-sdk/v<version>` | jars, POMs and Ivy descriptors |
| Rust SDK | `rust-sdk/v<version>` | the crate, depended on through the tag |
| Ruby SDK | `ruby-sdk/v<version>` | the gem, depended on through the tag |

Replace `<version>` below with the version you want from the
[releases page](https://github.com/rholshausen/pact-janus/releases). Each release's notes give its
exact install command.

## TypeScript and JavaScript

You need Node 22.6 or later. Install the release tarball by its URL:

```sh
npm install --save-dev https://github.com/rholshausen/pact-janus/releases/download/typescript-sdk/v<version>/pact-janus-<version>.tgz
```

The package is `pact-janus`. It loads as an ES module or from CommonJS, and has these entry points:

| Import | What it is |
|---|---|
| `pact-janus` | the DSL, `Janus`, `Verifier`, `ShapeRecorder` |
| `pact-janus/vitest` | `useJanus` and `useShapeRecorder` for Vitest |
| `pact-janus/jest` | the same for Jest |
| `pact-janus/pact` | pact-js's consumer and provider API, on the engine ([Moving from Pact](../more/moving-from-pact.md)) |
| `pact-janus/verifier` | pact-js's `Verifier` alone |

## Java and the JVM

You need Java 17 or later. The SDK is `io.pact.janus:janus-sdk`. Gradle can read the release in place:

```kotlin
repositories {
  mavenCentral()
  ivy {
    url = uri("https://github.com/rholshausen/pact-janus/releases/download")
    patternLayout {
      artifact("jvm-sdk/v[revision]/[module]-[revision](-[classifier]).[ext]")
      ivy("jvm-sdk/v[revision]/[module]-[revision].ivy.xml")
    }
    content { includeGroup("io.pact.janus") }
  }
}

dependencies {
  testImplementation("io.pact.janus:janus-sdk:<version>")
}
```

With Maven, download `janus-bindings-<version>.jar` and `janus-sdk-<version>.jar` with their POMs from
the release, and install each into your local repository:

```sh
mvn install:install-file -Dfile=janus-bindings-<version>.jar -DpomFile=janus-bindings-<version>.pom
mvn install:install-file -Dfile=janus-sdk-<version>.jar -DpomFile=janus-sdk-<version>.pom
```

then depend on `io.pact.janus:janus-sdk` with `test` scope.

| Module | What it is |
|---|---|
| `io.pact.janus:janus-sdk` | the DSL, the JUnit 5 extensions, `Verifier`, `ShapeRecorder` |
| `io.pact.janus:janus-bindings` | the engine protocol's types; `janus-sdk` depends on it |
| `io.pact.janus:janus-facade` | pact-jvm's consumer DSL and JUnit 5 extension, on the engine ([Moving from Pact](../more/moving-from-pact.md)) |

## Rust

Depend on the crate through its release tag:

```sh
cargo add --dev pact_janus --git https://github.com/rholshausen/pact-janus --tag rust-sdk/v<version>
```

That writes this to `Cargo.toml`:

```toml
[dev-dependencies]
pact_janus = { git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

`pact_janus` builds with no C toolchain. The release also carries `pact_janus-<version>.crate`, for a
build that vendors its dependencies.

## Ruby

You need Ruby 3.2 or later. Depend on the gem through its release tag, in your `Gemfile`:

```ruby
group :test do
  gem "pact_janus", git: "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"
end
```

`pact_janus` depends on no other gem. Keep the `git:` and `glob:`: it is not on RubyGems, where a gem of that
name would not be this one, and its gemspec is not at the repository's root.

| Require | What it is |
|---|---|
| `pact_janus` | the DSL, `PactJanus::Janus`, `Verifier`, `ShapeRecorder` |
| `pact_janus/rspec` | the same, with `use_janus`, `each_variant` and `use_shape_recorder` for RSpec |
| `pact_janus/minitest` | the same for Minitest |

The release has a second gem, `pact_janus_facade`, for a suite written with the `pact` gem
([Moving from Pact](../more/moving-from-pact.md#the-pact-gem)).

The release also carries `pact_janus-<version>.gem`, for a bundle that keeps its gems in `vendor/cache`. Bundler
checks the whole repository out, so on Windows a bundle in a deep directory may need
`git config --global core.longpaths true`.

## The engine the SDKs run

No SDK bundles the engine. Each SDK version is pinned to one `janus-engine` release, by version and by
the SHA-256 of each platform's binary. The first time a test runs, the SDK downloads that binary, checks
its digest, and keeps it in a cache. It never runs a file whose digest differs, and it never looks for
an engine on your `PATH`.

| Variable | What it does |
|---|---|
| `JANUS_ENGINE` | Run this `janus-engine` executable instead of the pinned one |
| `JANUS_ENGINE_CACHE` | Where downloaded engines are kept. Default: `pact-janus/engines` in your user cache directory |
| `JANUS_ENGINE_MIRROR` | Download from this server instead of GitHub, laid out as `<mirror>/v<version>/janus-engine-<triple>` |

In CI, cache the `JANUS_ENGINE_CACHE` directory between runs, or download the engine in an earlier
step and name it with `JANUS_ENGINE`. Behind a proxy, Node uses `HTTPS_PROXY` only when
`NODE_USE_ENV_PROXY=1` is set, the JVM uses its own proxy properties (`https.proxyHost`), and Ruby uses
`https_proxy`.

The engine is released for these platforms:

| Platform | Target triple |
|---|---|
| Linux, x86-64 | `x86_64-unknown-linux-musl` |
| Linux, ARM64 | `aarch64-unknown-linux-musl` |
| macOS, Intel | `x86_64-apple-darwin` |
| macOS, Apple silicon | `aarch64-apple-darwin` |
| Windows, x86-64 | `x86_64-pc-windows-msvc` |

The Linux binaries are statically linked, so they run on any distribution, Alpine included.

## The janus CLI

`janus` verifies providers, publishes to a Pact Broker, explains matching plans and runs
`janus check`. Download the binary for your platform from the
[latest engine release](https://github.com/rholshausen/pact-janus/releases/latest), check it, and put it
on your `PATH`:

```sh
VERSION=<version>
TRIPLE=x86_64-unknown-linux-musl
BASE=https://github.com/rholshausen/pact-janus/releases/download/v$VERSION

curl -fsSLO "$BASE/janus-$TRIPLE"
curl -fsSLO "$BASE/SHA256SUMS"
sha256sum --check --ignore-missing SHA256SUMS     # macOS: shasum -a 256 --check --ignore-missing SHA256SUMS

install -m 755 "janus-$TRIPLE" ~/.local/bin/janus
janus version
```

On Windows, download `janus-x86_64-pc-windows-msvc.exe` and rename it to `janus.exe`.

Every file in a release is attested by the workflow that built it. With the GitHub CLI you can check
where a file came from:

```sh
gh attestation verify "janus-$TRIPLE" --repo rholshausen/pact-janus
```

### The plugin bridge

You only need `janus-plugin-bridge` to verify or write pacts that use a
[Pact plugin](https://docs.pact.io/plugins) (protobuf, gRPC, CSV and others). Download
`janus-plugin-bridge-<triple>` from the same release as the engine, and put it beside `janus` named
`janus-plugin-bridge` (`janus-plugin-bridge.exe` on Windows), or name it with `JANUS_PLUGIN_BRIDGE`. See
[Components and plugins](../more/components-and-plugins.md).

## Logging

How much the engine logs is set the way your language sets logging:

| SDK | How |
|---|---|
| TypeScript | the `logLevel` option, else `LOG_LEVEL`, else `warn`, as in pact-js |
| JVM | the SLF4J logger `io.pact.janus.engine` (`logging.level.io.pact.janus.engine=debug` under Spring Boot) |
| Rust | your `tracing` subscriber's level, under the target `pact_janus::engine` |
| Ruby | the `Logger` given as `logger:`, at its level, else `warn` on standard error |
| CLI | `--log-level <level>`, else `RUST_LOG`, else `warn` |

`RUST_LOG`, when it is set, overrides all of them.
