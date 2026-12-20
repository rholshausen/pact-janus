# Pact Janus
> The rebuild of the Pact framework from the ground up

<table>
<tr>
<td width="140">
  <img src="./Documentation/pact-janus-logo.svg" width="120" alt="pact-janus logo" />
</td>
<td>

A ground-up redesign and rebuild of the Pact contract testing framework based on the [RFC Pact MkII](https://github.com/pact-foundation/roadmap/pull/146).

Janus is the Roman god of doorways, transitions, and duality (two faces looking in opposite directions).

Pact is a testing framework with duality (consumer and provider looking in opposite directions).

</td>
</tr>
</table>

**Status:** usable, and not yet 1.0. The engine, the `janus` CLI and SDKs for TypeScript, the JVM and
Rust are [released](https://github.com/rholshausen/pact-janus/releases) and being tried by their first
users. `janus verify` verifies today's v1–v4 pacts as today's verifier does, so a provider can adopt it
first. Breaking changes are still possible before 1.0, and each release's changelog says what they are.
"Janus" is a codename: the name is the Pact community's to choose.

**Documentation:** the [user guide](Documentation/guide/README.md), also published at
[rholshausen.github.io/pact-janus](https://rholshausen.github.io/pact-janus/), covers installing it,
writing consumer tests, verifying providers, the Pact Broker, `janus check`, and moving from Pact.

![The demo: a consumer test, verification with hooks, janus check, widening and fixing](demo/demo.gif)

## What it is

The RFC keeps Pact's core idea: consumer-driven contracts, captured by the consumer and replayed
against the provider. It rebuilds everything underneath. Janus is that design:

- **One engine, thin SDKs.** A single Rust engine behind a versioned, document-based protocol.
  TypeScript, JVM and Rust SDKs that hold no matching logic, all held to one shared conformance suite.
- **Declarative interactions, compiled plans.** An interaction compiles to a matching plan that
  `janus explain` prints. Existing v1–v4 pacts compile to plans too, and verify unchanged.
- **Everything is a component.** HTTP, JSON, XML and OAuth2 are components behind the same interfaces a
  third-party one uses. A `text/csv` component written from the docs alone runs as WASM, distributed
  as an OCI artifact, and today's Pact plugins run through a bridge.
- **Shapes with honest optionality.** `optional`, `anyOf`, `oneOf`, `eachLike`. Each declared variation
  is a variant the consumer test must pass. Providers can publish their own shapes, and `janus check`
  finds what they may send that a consumer never tested.
- **Scriptable lifecycle.** Hooks for auth, provider state and more, declared in configuration, with
  JavaScript as the escape hatch.

It began as a prototype, built to test the RFC's bets against real code, and the real build hardened
that prototype in place
([ADR 0027](Documentation/decisions/0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md)).
What the prototype found is kept as [its record](Documentation/prototype/README.md), starting with the
[community report](Documentation/prototype/prototype-report.md).

## Where the build is going

The [staged implementation plan](Documentation/staged-implementation-plan.md) is the live plan. Every
item in it has an id (`S0.1`, `S1.4`, …), a size, and an exit that CI, a corpus or a measurement can
check. Its stages, in order:

| Stage | What it delivers |
|---|---|
| **0** Foundations | Plan grammar v1, CI on Linux, macOS and Windows, a release pipeline for signed engine binaries, the benchmark trend, and a codename that can be renamed mechanically |
| **1** A drop-in provider verifier | Providers switch verifiers at no cost: every existing v1–v4 pact verifies exactly as it does today, measured by a differential harness against today's verifier |
| **2** The consumer engine, and the JS and JVM SDKs | The SDKs ship as the next major version of pact-js and pact-jvm, with a compatibility facade for today's DSL, and graduate into those repositories |
| **3** Shapes and variants in the DSLs | The RFC's answer to optional fields, delivered to users |
| **4** Provider shapes and the subsumption check | Catching what a provider may send that no consumer tested |
| **5** Plugins as the core design | The component model, opened to the ecosystem |
| **6** Breadth | More SDKs, each written from the SDK specification and held to the conformance suite |

Stages 0 to 5 are built. What remains of them waits on people outside this repository: providers
piloting the verifier, a component written by someone outside the core team, and the Pact Broker's
support for Janus contracts and provider shapes. Stage 6 has started, with the Rust SDK.

Providers come first because a provider that can switch verifiers at no cost lets consumers adopt the
new format without breaking anyone. The plan also says what is deliberately left open, what would
reopen it, and which questions are the community's rather than this repository's.

## Try it

To use a release, follow the guide's [installation page](Documentation/guide/getting-started/installation.md)
and [first consumer test](Documentation/guide/consumer-tests/writing-a-consumer-test.md).

To run the whole loop from this repository, you need a recent stable Rust toolchain (see
`rust-toolchain.toml`), libclang (the engine embeds QuickJS), and Node 22.6 or later with npm.

```sh
demo/run.sh                  # the RFC's whole loop, step by step (press Enter between steps)
```

Or drive the pieces yourself:

```sh
cargo build                                                   # engine, CLI (janus, janus-engine), sample provider
target/debug/janus explain samples/order-service/pacts/web-app-order-service.json   # the matching plan
target/debug/janus upgrade samples/order-service/pacts/web-app-order-service.json   # v3 pact -> contract, and what changed
target/debug/janus check samples/order-service/pacts/web-app-order-service.json \
  --provider-shape samples/order-service/shapes/                                   # what the consumer never tested
```

`janus verify` needs a running provider. The [demo](demo/README.md) and the
[sample provider's README](samples/order-service/README.md) show how.

## Building and testing

```sh
cargo test                                    # Rust workspace: engine, CLI, tools, golden corpora
(cd sdks/typescript && npm ci && npm test)    # TypeScript SDK, against a real janus-engine
(cd sdks/jvm && ./gradlew build)              # JVM SDK (JDK 17)
(cd sdks/rust && cargo test --workspace)      # Rust SDK
cargo run -p pact_janus_conformance -- check target/conformance/*.json   # every SDK conformant
cargo run -p pact_janus_doc_links             # every relative link in the documentation resolves
(cd Documentation/guide && mdbook build)      # the user guide, into target/guide
```

CI runs all of that on Linux, macOS and Windows, and also clippy, rustfmt, the `wasm32-wasip2` build,
schema-compatibility checks, the SDK thinness audit and `demo/run.sh --ci`. [CONTRIBUTING.md](CONTRIBUTING.md) has the practicalities,
including the change file a pull request needs when it changes what a release ships, and how a release is made.

## What is where

| Path | |
|---|---|
| [`engine/`](engine) | The kernel (plan compiler and interpreter, shapes, variants, subsumption, the protocol), the built-in HTTP, JSON and OAuth2 components, the hooks host, the WASM component loader, and the engine itself as a WASM component for offline use |
| [`cli/`](cli) | `janus` (`verify`, `publish`, `check`, `derive`, `explain`, `upgrade`, `component`) and `janus-engine`, the subprocess every SDK embeds |
| [`sdks/`](sdks/README.md) | The TypeScript, JVM and Rust SDKs, with generated protocol bindings. Incubated here; they graduate into pact-js, pact-jvm and pact-reference (ADR 0027, ADR 0124) |
| [`conformance/`](conformance) | The shared corpus of cases every SDK must pass |
| [`corpora/`](corpora/README.md) | Golden matching corpora: input, expected plan, expected result |
| [`samples/order-service`](samples/order-service/README.md) | The sample provider, with deliberate variance, auth and v3 provider states |
| [`demo/`](demo/README.md) | The RFC loop as a runnable, recorded walkthrough |
| [`components/`](components/protobuf/README.md) | Components the project ships that are not built in: the protobuf content component |
| [`plugin-bridge/`](plugin-bridge/README.md) | `janus-plugin-bridge`, which serves today's Pact plugins to the engine as components |
| [`third-party/`](third-party) | Components written as a third party would, from the published interfaces only |
| [`benchmarks/`](benchmarks) | The `pact_ffi` baseline and the Janus performance harness, whose numbers CI adds to a [trend chart](https://rholshausen.github.io/pact-janus/bench/) on every merge |
| [`tools/`](tools) | The checkers CI runs: schema compatibility, the corpora, conformance, SDK thinness, binding generation, documentation links |
| [`spikes/`](spikes/README.md) | The findings of the prototype's time-boxed experiments. Findings only: their code is gone |
| [`Documentation/`](Documentation) | [The user guide](Documentation/guide/README.md), the staged plan, the specifications, the decisions (ADRs), the charter, and [the prototype's record](Documentation/prototype/README.md) |

## Key documents

For users:

- [User guide](Documentation/guide/README.md): installing, consumer tests, provider verification, the
  Pact Broker, `janus check`, and moving from Pact. Published at
  [rholshausen.github.io/pact-janus](https://rholshausen.github.io/pact-janus/).
- Migration notes, option by option: [verifier](Documentation/verifier-migration.md),
  [consumer tests](Documentation/consumer-test-migration.md),
  [provider tests](Documentation/provider-test-migration.md).

The build:

- [Staged implementation plan](Documentation/staged-implementation-plan.md): what carries over from
  the prototype, the build order, the gates that could change it, and the questions for the community.
- [Specifications](Documentation/specs): the engine protocol, shape language, variant semantics, plan
  grammar, contract file, component interfaces, lifecycle hooks, subsumption check and SDK
  specification. Normative for the code.
- [Decision records](Documentation/decisions/README.md): every contested choice, and what would reopen it.

[The prototype's record](Documentation/prototype/README.md):

- [Community report](Documentation/prototype/prototype-report.md): the short version, for everyone.
- [RFC feedback](Documentation/prototype/rfc-feedback.md): every question the RFC left open, answered
  with evidence.
- [Phase 9 findings](Documentation/prototype/phase-9-findings.md): what using the prototype turned up.
  The staged plan cites them by number.
- [Charter](Documentation/charter.md) and [project plan](Documentation/prototype/project-plan.md): what
  the prototype set out to prove, and how.

## Get involved

Problems and questions are welcome as [issues](https://github.com/rholshausen/pact-janus/issues). The
design discussion happens on the [RFC pull request](https://github.com/pact-foundation/roadmap/pull/146).

## License

[Apache 2.0](LICENSE).
