# Pact Janus user guide

Pact Janus is a contract testing tool. It keeps the idea that made [Pact](https://docs.pact.io)
useful (the consumer of an API writes down what it needs, and the provider proves it supplies it)
and rebuilds everything underneath it.

- **A consumer test describes what it needs as shapes.** An `integer`, a member that is `optional`,
  a list `eachLike` an element, one of a few values `anyOf`. Your client code runs against a mock
  server, and the test records a **contract**.
- **Every variation you declare is tested.** If a field is optional, your code is run once with it and
  once without it. If a status can be `PENDING` or `SHIPPED`, it is run with each. These runs are
  **variants**, and a contract is only written when every one of them passes.
- **A provider verifies the contract** with the `janus verify` command, or from its own test suite. It
  replays each variant, setting up the provider state each one needs.
- **A provider can also say what it may send**, as a **provider shape** recorded from its own tests
  or derived from an OpenAPI or AsyncAPI document. `janus check` compares the two and tells you,
  before you deploy, what a provider may send that no consumer has tested.
- **It reads the pacts you have today.** `janus verify` verifies v1 to v4 pact files as today's
  verifier does, and there is a compatibility layer for existing pact-js, pact-jvm and Rust tests.

One engine, written in Rust, does all of the matching. The CLI and every language SDK drive that
same engine, so a contract means the same thing in TypeScript, Java, Rust and Ruby.

## Where to start

| If you want to… | Read |
|---|---|
| understand the moving parts first | [Concepts](getting-started/concepts.md) |
| install an SDK or the CLI | [Installation](getting-started/installation.md) |
| write your first consumer test | [Writing a consumer test](consumer-tests/writing-a-consumer-test.md) |
| verify a provider against contracts or pacts | [Verifying with the CLI](provider-tests/verifying-with-the-cli.md) or [Verifying in a test](provider-tests/verifying-in-a-test.md) |
| keep your existing Pact tests and move them over | [Moving from Pact](more/moving-from-pact.md) |
| know whether it is ready for you | [Project status](more/status.md) |

## Languages

| Language | Consumer tests | Provider tests | Test frameworks |
|---|---|---|---|
| TypeScript / JavaScript (Node 22.6+) | yes | yes | Vitest, Jest, or any other |
| Java and the JVM (Java 17+) | yes | yes | JUnit 5, Spock 2 |
| Rust | yes | yes | `cargo test`, `#[tokio::test]` |
| Ruby (3.2+) | yes | yes | RSpec, Minitest, or any other |
| Any language | | `janus verify`, the CLI | |

## About the name

"Janus" is a codename. The project is the build of the
[Pact MkII RFC](https://github.com/pact-foundation/roadmap/pull/146), and its final name is the Pact
community's to choose. The packages, commands and file names in this guide carry the codename for now.

## Contributing to this guide

The guide is plain Markdown in
[`Documentation/guide/`](https://github.com/rholshausen/pact-janus/tree/main/Documentation/guide), and
every page has an edit link. It is published to
[rholshausen.github.io/pact-janus](https://rholshausen.github.io/pact-janus/) on every merge to `main`.
