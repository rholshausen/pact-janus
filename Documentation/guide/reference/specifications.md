# Specifications and design records

This guide says how to use Pact Janus. What it does, exactly, is set down in specifications, which are
normative for the code: when the guide and a specification disagree, the specification is right and the
guide has a bug.

## Specifications

| Specification | Governs |
|---|---|
| [Shape language](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/shape-language/spec.md) | what each shape accepts, how shapes compose, and the variant dimensions they contribute |
| [Variant semantics](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/variant-semantics/spec.md) | which variants run, how they are named, and how they drive provider states |
| [Contract file](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/contract-file/spec.md) | the `.janus.json` format, and converting v1–v4 pacts |
| [Lifecycle hooks](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/lifecycle-hooks/spec.md) | hook points, `verifier.janus.yaml`, and the scripted-hook API |
| [Subsumption check](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/subsumption-check/spec.md) | provider shapes, `janus check`'s findings, and its policy |
| [Plan grammar](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/plan-grammar/spec.md) | the plans `janus explain` prints |
| [Component interfaces](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/component-interfaces/spec.md) | transports, content types, matchers and generators, and hooks as components |
| [Engine protocol](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/engine-protocol/spec.md) | every message between an SDK and the engine |
| [SDK specification](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/sdk-specification/spec.md) | what an SDK is, and the [behavioural specification](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/sdk-specification/behavioural-spec.json) every SDK implements |

## Per-SDK details

Each SDK has a README and a style guide recording how it spells each part of the specification, its
errors, and its test-framework integration:

| SDK | README | Style guide |
|---|---|---|
| TypeScript | [README](https://github.com/rholshausen/pact-janus/blob/main/sdks/typescript/README.md) | [STYLE.md](https://github.com/rholshausen/pact-janus/blob/main/sdks/typescript/STYLE.md) |
| JVM | [README](https://github.com/rholshausen/pact-janus/blob/main/sdks/jvm/README.md) | [STYLE.md](https://github.com/rholshausen/pact-janus/blob/main/sdks/jvm/STYLE.md) |
| Rust | [README](https://github.com/rholshausen/pact-janus/blob/main/sdks/rust/README.md) | [STYLE.md](https://github.com/rholshausen/pact-janus/blob/main/sdks/rust/STYLE.md) |
| Ruby | [README](https://github.com/rholshausen/pact-janus/blob/main/sdks/ruby/README.md) | [STYLE.md](https://github.com/rholshausen/pact-janus/blob/main/sdks/ruby/STYLE.md) |

## Design decisions

Every contested choice, and what would reopen it, is an
[architecture decision record](https://github.com/rholshausen/pact-janus/blob/main/Documentation/decisions/README.md).
The [staged implementation plan](https://github.com/rholshausen/pact-janus/blob/main/Documentation/staged-implementation-plan.md)
is the plan for the rest of the build. Pact Janus began as a prototype of the
[Pact MkII RFC](https://github.com/pact-foundation/roadmap/pull/146); its
[record](https://github.com/rholshausen/pact-janus/blob/main/Documentation/prototype/README.md) explains
what that prototype found.

## Examples in the repository

- [`demo/`](https://github.com/rholshausen/pact-janus/tree/main/demo): the whole loop, a consumer test,
  verification with hooks, `janus check`, widening the contract and fixing the consumer, as a script you
  can run.
- [`samples/order-service`](https://github.com/rholshausen/pact-janus/tree/main/samples/order-service): a
  sample provider with provider states, authentication, a recorded shape and an OpenAPI document.
- [`third-party/janus-csv`](https://github.com/rholshausen/pact-janus/tree/main/third-party/janus-csv): a
  component written from the published interfaces alone.
