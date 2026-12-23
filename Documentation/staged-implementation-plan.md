# Staged implementation plan for Pact MkII

Plan task **9.4**, the prototype's last. **Date:** 2026-09-24; **revised 2026-10-11** (see
[Revision](#revision)). **Inputs:** [RFC feedback](prototype/rfc-feedback.md) (9.2), the
[community report](prototype/prototype-report.md) and [demo](../demo/README.md) (9.3), the
[performance report](prototype/performance-report.md) (9.1), the [Phase 9 findings](prototype/phase-9-findings.md), the
[kernel-boundary review](prototype/kernel-boundary-review.md), the [decision records](decisions/README.md) and
their tripwires, and the [reuse inventory](prototype/reuse-inventory.md) (task 0.2).

This is a plan for building the real thing, written by the people who built the prototype. It says:
- what should carry over from Janus, and what should not;
- the order to build in, and how to tell each stage is done;
- which decisions are deliberately left open, and what will reopen them;
- which questions belong to the community rather than to this plan.

It is a proposal for the RFC process, not a commitment on anyone's behalf. Since the revision it is also
the **live plan for this repository**: work on the real build is tracked against the item ids below
(`S0.1`, `S1.4`, …), the way the prototype's work was tracked against the project plan's task numbers.
The two numbering schemes never collide: the project plan's are bare (`1.6`, `G1`), this plan's carry an
`S`.

## Contents

1. [Principles](#1-principles)
2. [What carries over from Janus](#2-what-carries-over-from-janus)
3. [The stages](#3-the-stages)
4. [Reassessment gates](#4-reassessment-gates)
5. [Known debt, by stage](#5-known-debt-by-stage)
6. [Risks](#6-risks)
7. [Questions for the community](#7-questions-for-the-community)
8. [Closing the prototype](#8-closing-the-prototype)
9. [Revision](#revision)

## 1. Principles

Each of these is something the prototype learned, not a preference.

1. **Providers first.** A provider switches verifiers at no cost if the new one verifies every existing
   pact exactly as the old one did. Consumers can then adopt the new format without breaking a single
   provider. That is the RFC's migration path, and the prototype showed it is reachable: v1–v4 pacts
   compile to plans that agree with the Pact specification's test cases on 583 of 583 in scope, and
   verify unchanged against a provider that was never modified (tasks 3.5, 5.4).
2. **The protocol is the compatibility surface, not the embedding.** SDKs talk to the engine through
   schema-governed frames over a frozen pipe (ADR 0002). That is what let the WASM-versus-subprocess
   decision change late without touching either SDK's idiomatic layer (ADR 0023), and it is what keeps
   the reassessment in §4 cheap.
3. **The specification grows with the code.** The specs, their schemas, the golden corpora and the
   conformance suite are the executable specification the RFC promised. In Janus every behaviour change
   landed with a corpus or conformance change, and the conformance suite found an engine bug that the
   engine's own tests had pinned (finding 34). The real build keeps that rule from its first commit.
4. **Thin SDKs are enforced, not hoped for.** A CI audit counts every SDK source file by layer and fails
   the build when a hand-written layer outgrows its budget (task 6.5). SDKs stay thin because the build
   says so.
5. **Decide what the evidence decides; name the rest.** Janus left some questions open on purpose
   (§4), each with the event that should reopen it. The real build should keep those open until that
   event happens, and not settle them by accident in code.
6. **Every item is addressable and has an exit.** An item in §3 has an id, a size, and a test that says
   when it is done: a corpus case, a conformance case, a CI job, or a measurement. "Exactly as today"
   is a claim a harness checks (S1.1), not a feeling.

## 2. What carries over from Janus

Janus was built to be thrown away, and most of its *code* can be. What carries over is mostly the
*specification*: the documents, schemas and test corpora that say what the engine must do, whoever
writes it. Much of the kernel is worth keeping too, because it was held to those specifications
throughout. "Graduates" means it moves into the real build and is hardened there. "Seed" means it is the
first draft of something that will be rewritten against the final specification.

| Janus part | Verdict | Why, and what it needs |
|---|---|---|
| **Specifications and schemas** (`Documentation/specs/`: engine protocol, shape language, variant semantics, plan grammar, contract file, component interfaces, lifecycle hooks, subsumption check, SDK specification) | **Graduates**, as the v1 drafts of the executable specification | Every one was implemented against, and every change since Phase 2 was made in the spec first. They need community review, and the open items in §5 folded in. Where they live is a community question (§7). The SDK specification covers the consumer side only; the provider side is S1.14 |
| **Golden corpora, conformance suite, and their checkers** (`corpora/`, `conformance/`, `tools/schema-compat`, `tools/corpus`, `tools/conformance`, `tools/thinness`) | **Graduates** | These are what "conformant" and "compatible" mean. The pact-specification test cases the legacy harness runs should join them; since S1.22 it runs all 741 and skips none. The conformance suite covers the compatibility facades and per-language refusals since S2.6, and the Janus DSL's test-framework integrations since S2.19 |
| **The protocol-level test client** (`cli/tests/janus-engine-node`) | **Graduates**, as the engine's own protocol suite | It drives `janus-engine` frame by frame with no SDK in the way, which is the test the protocol's compatibility policy (engine-protocol spec §11) needs and the SDK suite cannot give |
| **Kernel** (`engine/kernel`: plan compiler and interpreter, legacy v1–v4 compiler, shapes, variants, subsumption, contract model, upgrade, protocol dispatcher) | **Graduates**, with hardening | About 17,000 lines, all of it under the specs and corpora. The interpreter and plan grammar are the pact-reference v2 engine, forked with provenance (ADR 0004). Before it is the real kernel: rename its actions to plan grammar v1 (ADR 0026; S0.1); remove the two HTTP-shaped assumptions (kernel-boundary review 8, 9; S1.7); move the permanently HTTP-shaped legacy compiler behind a marked boundary (kernel-boundary review 3, 6; S1.11); start its background work through its embedding, never `thread::spawn` itself (ADR 0062; S2.1); cache per-variant plans (finding 28; S2.3) |
| **Built-in JSON content, OAuth2 hook, hooks host** | **Graduate** | Small, specified, tested. The hooks host needs credential redaction reviewed for production (S1.9), and the kernel's content-detector slot needs to become a registry so `match:content-type` runs in live exchanges and verification (S1.10) |
| **Built-in HTTP transport** (`engine/component-http`) | **Rewrite, in two halves** | It is threaded (`tiny_http`, one thread per server), was never built for WASM, and has no media-type or list-header semantics (finding 1). The **client** half (verification: TLS, proxies, timeouts) is stage 1 (S1.5); the **server** half (mocks: hyper on a thread of its own, ADR 0062) is stage 2 (S2.1); the `http:media-type` operator is stage 3 (S3.3) |
| **WASM component host and OCI distribution** (`engine/component-host`, `janus component push/pull`) | **Graduates** | It already does digest pinning, content-addressed caching and a tamper-testing registry. Needs findings 15–17 decided, and signing (S5.1) |
| **Out-of-process component loader** (spike 8.3) | **Rewrite, if kept** | Spike code. It proved the boundary exists, and findings 18–20 say what a real one must do differently (S5.5) |
| **CLI** (`janus explain`, `upgrade`, `check`, `component`) | **Graduates** | `verify` graduates too, but it has no broker integration, no TLS options, no generator support and no flag parity with today's verifier CLI (stage 1a) |
| **`janus-engine` subprocess binary** | **Graduates** | The primary embedding (ADR 0023). Needs a release pipeline for one statically linked binary per target triple, and real Windows and macOS CI (S0.2, S0.4) |
| **WASM engine artifact** (`benchmarks/janus/engine-wasm`) | **Graduates as the offline artifact** | Moves into `engine/` with its own CI build (S0.4), for explain, upgrade and check in hosts that want no native binary (ADR 0023 decision 2); the broker's recompute-on-read embedding is its first real host (S4.5) |
| **TypeScript and JVM SDKs** | **Seeds** | They prove the model: generated bindings, a few hundred lines of idiomatic layer, and conformance. But their DSL is Janus's, not the one the community will design, they have no compatibility facade for today's pact-js and pact-jvm DSLs, and they have no provider side at all. Keep the bindings pipeline (`tools/bindings`) and the drivers; rewrite the idiomatic layers (S1.15, S2.4, S2.5) |
| **Sample provider, demo, third-party CSV component** | **Graduate as examples and fixtures** | The demo is the clearest end-to-end regression test there is, and CI already runs it. The sample provider's v3 pact is the first entry in S1.1's fixture corpus |
| **Benchmark harnesses** (`benchmarks/`) | **Graduate** | As the CI trend line plan §14 promised and 9.1 found had never run (S0.3). Gate E cannot fire without it |
| **Spikes** (`spikes/`) | **Findings only** | Their code is not a starting point, and their findings are already in the ADRs |

The reuse inventory (task 0.2) noted what Janus took from pact-reference. The real build happens in
this repository ([ADR 0027](decisions/0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md)):
the engine, specs, CLI, corpora and conformance suite stay together permanently as the executable
specification, and the SDKs are incubated here and graduate into pact-js and pact-jvm at stage 2's
exit. Whether the permanent part later moves beside `pact_matching` in pact-reference is §7's second
question, and a subtree move if it does.

## 3. The stages

Sizes are relative to each other: **S**, **M**, **L**, **XL**, where an L stage is roughly twice an M.
Each one weighs two things: what the stage needs that Janus does not have, and the hardening its Janus
parts need to become production code. They are not calendar estimates. Janus was built in seven weeks
of heavily AI-assisted work, which says nothing about a volunteer team's pace. They do say which stages
are big.

```
 0a Foundations, now ──► 1a CLI verifier ──► 1b Provider integrations ──► 2 Consumer engine + JS/JVM
                                                      │                            │
                                 0b Foundations, community ◄─┘ (once people can run their pipelines)
                                                                                   ▼
          6 Breadth ◄── 5 Plugins ◄──┬── 4 Provider shapes ◄── 3 Shapes and variants
                                     └── A AI-assisted layer (optional)
```

Stage 0a can start today. Stage 0b waits on §7, and §7's answers are not expected until people can run
their existing CI pipelines on the real thing, which is stage 1's exit: a prototype invites playing, not
an opinion. So nothing before stage 2 blocks on 0b, the codename stays until then, and S0.5 makes the
eventual rename mechanical rather than forbidding it. Stage 1a ships value on its own; 1b makes it a
product for the ecosystems that verify inside a test. Stages 4 and 5 can overlap once stage 3's contract format is
frozen. Stage 6 starts with SDKs as soon as stage 2 has proven the SDK model on two languages.

Every item below is `S<stage>.<n>` with a size and an exit. An item's exit is the thing CI, a corpus or
a measurement can check; where an item is a decision, its exit is an ADR. An item that has met its exit
says so in a *Done* line under it, with the date and anything the exit did not foresee.

### Stage 0a: Foundations that can start now — **S**

Engineering with no dependency on a community answer. All of it happens in this repository (S0.6).

- **S0.1 Plan grammar v1** (ADR 0026) — **S**. Every action namespaced, the six core families reserved,
  the legacy-only actions moved to `legacy`, and v0 fragments read through the one-to-one mapping.
  A rename across the interpreter, both compilers, every corpus snapshot and every `explain` example
  in the specs, with no verdict changing. First, because nothing is cheaper before anything else forks
  the corpora, and because `explain` output must not reach users under v0.
  *Exit:* every corpus case passes with renamed snapshots only; `component/hello` lists v1 and v0 in
  `plan-grammar-versions`; `third-party/janus-csv` loads unmodified through the v0 mapping; a component
  declaring a reserved namespace is refused at load, by name.
  *Done 2026-10-11.* All 22 corpus cases pass. Undoing the rename textually on the 28 corpus files that
  changed gives back the previous commit's bytes, so nothing but names moved. Two of the 28 are
  `case.json` files, not snapshots: an expected mismatch records the action that failed, and two of
  those are legacy-only actions that were renamed. Their status, path and message are unchanged. The
  specification is [plan grammar v1](specs/plan-grammar/spec.md), with its schemas in a new `v1`
  directory beside `v0`'s, and §4.7 of it is the v0 mapping. A fragment is held to the grammar it
  declared, and `explain` shows every fragment in v1's names. v0 also reserved a `convert` family that
  never had an action; ADR 0026 reserves six namespaces and that is not one, so v1 does not.
  One thing the rename made visible and did not fix, because fixing it changes behaviour: a shape whose
  operator is spelled in a reserved namespace (`"shape": "legacy:only-entries"`) compiles straight to
  that core action, which plan grammar §4.5 and §5.3 say the shape compiler must never emit. v0 had the
  same hole under the old names. It is S0.13.
- **S0.2 CI on Linux, macOS and Windows for the whole workspace** — **S**. The prototype ran real
  Windows only for spike 8.3. ADR 0023 makes the subprocess every SDK's primary embedding, so the
  kernel, CLI, `janus-engine` and both SDK suites run on all three.
  *Exit:* the CI matrix is green on three operating systems, including the SDK conformance runs.
  *Done 2026-10-11.* The `rust` and `sdks` jobs are a matrix over Linux, macOS and Windows; the checks
  that only read the repository run once, in a job of their own. macOS passed at the first run. Windows
  took four, and what it found is the reason the item exists:
  - a Unix-only `tiny_http` variant matched on in the HTTP component and the sample provider, so
    neither compiled;
  - three places that read meaning out of a path's separator: the specification test-case harness
    took 61 request cases for responses, the conformance lint found no case where its id said it
    belonged, and two hooks-loader tests expected a `/` join;
  - **the two SDKs disagreed**, in one conformance case of 47. A component reference that begins at
    the root and names no drive is absolute to Node and relative to Java, so the JVM SDK rewrote what
    the TypeScript SDK passed as written. The behavioural specification now states the rule on the
    text rather than on a path library's answer, and the JVM SDK follows it;
  - test fixtures that named `/bin/sh` or put a Windows path in a double-quoted YAML string, and a
    checkout that needed `.gitattributes` to stay LF.
  Spike 1.3's open risk has a test of its own now, on all three: `janus-engine` exits when its stdin
  closes, with a mock transport still serving and no `engine/shutdown` sent. The protocol-level Node
  client, which was never in CI, runs on all three as well.
  Three things run on fewer than three systems, each for a stated reason in the workflow: the real OCI
  registry (containers are Linux-only on the runners; elsewhere the tests use the in-process one), the
  bindings regeneration check (what it writes does not depend on where it runs), and the demo (Linux
  and macOS: it is a bash walkthrough built on symbolic links and job control).
- **S0.3 Benchmark trend in CI** — **S**. The harness plan §14 promised and 9.1 found had never run.
  Trend, not gate. Gate E (frame encoding) and gate C (contract packaging) can only fire on this data.
  *Exit:* every merge to `main` records the 1.7 scenarios against Janus and the chart is linkable.
  *Done 2026-10-11.* The chart is <https://rholshausen.github.io/pact-janus/bench/>, and its first
  point is the merge that added it (`497fc53`). The `Benchmarks` workflow runs the Janus harness in all
  three embeddings on every push to `main` and records 51 numbers: each scenario's headline, the
  arming share of a mock exchange, the per-interaction and per-variant costs, throughput, and the
  WASM component's compile time and size. They are kept on the `gh-pages` branch by
  `benchmark-action/github-action-benchmark`, pinned by commit, in the only job in this repository's
  CI that can write to it. Nothing fails for being slower. A pull request that touches the harness
  measures and compares, and records nothing.
  The numbers are a shared runner's: the mock-server scenarios run two to four times slower there
  than on the machine the hand-recorded results in `benchmarks/results/` come from, and they move
  between runs. So the chart answers "did
  this get worse over the last twenty merges", which is what gates E and C ask, and not "how fast is
  Janus", which `benchmarks/results/` and the performance report answer. The harness had not been
  built or tested by CI before this; its tests run in the workflow now, and it had survived S0.1
  and S0.13 unbroken.
- **S0.4 Release pipeline** — **M**. One statically linked `janus-engine` per target triple, signed,
  with checksums the SDKs verify on download; the CLI the same way; and the WASM offline artifact moved
  from `benchmarks/janus/engine-wasm` into `engine/` with its own build. The signing scheme is chosen
  here and recorded as an ADR.
  *Exit:* a tagged release publishes signed binaries for at least five triples and the WASM artifact,
  and an SDK resolves one by version.
  *Done 2026-10-12.* The release is [v0.1.0](https://github.com/rholshausen/pact-janus/releases/tag/v0.1.0),
  built from `f91e51c`: `janus-engine` and `janus` for `x86_64-unknown-linux-musl`,
  `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin` and
  `x86_64-pc-windows-msvc`, `janus-engine.wasm`, and a `SHA256SUMS` over them. Each binary was checked
  for dynamic dependencies and run on a runner of its own operating system before it was staged. All
  twelve files carry a build provenance attestation naming `release.yml` at that commit, and
  `gh attestation verify` passes on each. The TypeScript SDK resolves it: `sdks/engine-release.json`
  pins 0.1.0 and the engine's digest for each triple, and with `JANUS_ENGINE_RELEASE=1` its suite
  fetched the Linux binary, checked it against the pin and passed all 89 tests on it.
  Two decisions came with it. How a release's version is decided is
  [ADR 0028](decisions/0028-change-files-decide-a-releases-version-and-merging-their-pull-request-releases.md):
  change files read by knope, a release made by merging the pull request that consumes them, and no
  credential that outlives a workflow run. The signing scheme is
  [ADR 0029](decisions/0029-attest-what-a-release-built-and-let-an-sdk-verify-the-digest-it-pins.md):
  keyless attestations, and a digest the SDK pins beside the version. The WASM artifact is the
  `engine/wasm` crate, and the world it ships exports the pipe alone: the benchmark harness's
  interface is behind a feature no release builds with.
  What the exit did not foresee:
  - knope refuses a change file that names no package, so a change nobody who pins the engine could
    notice is declared in the pull request's description (`No-Changeset: <why>`), not by an empty
    file. And before 1.0 knope moves the numbers one place down, so the first version had to be given
    to it;
  - a component's export names are not symbols a native linker accepts, so `engine/wasm` is a
    workspace member that is empty on any target but wasm32, with lints of its own;
  - the released Linux binaries are musl builds, and the trend S0.3 records measures a glibc build of
    the same commit. Nobody has measured the difference;
  - Windows on ARM is not built;
  - the first release broke the build after it. The benchmark harness is a workspace of its own that
    depends on this one's crates by path, so its lockfile names them at a version, and preparing the
    release refreshed only the root one. The harness's build on the release commit rewrote its
    lockfile in place, and the Benchmarks workflow could not switch branches to record its point,
    which is lost. `knope prepare-release` refreshes that lockfile now, and CI resolves every
    lockfile that names a workspace crate with `--locked`, on every pull request.
  Left for S0.10: the resolver is the TypeScript suite's, run by hand on one platform. The JVM SDK
  has none, no CI job resolves a release, and the pin was written by copying five digests, which is
  the tool S0.10 owes.
- **S0.5 Rename-ready under the codename** — **S**. "Janus" stays, everywhere, until §7.1 is
  answered, which is expected late (§3's preamble). What stage 0 does is make the rename a mechanical
  change rather than an archaeology: every surface the name reaches is defined in one place per
  surface, and a rehearsal proves the change is complete. The surfaces: crate and package names
  (`pact_janus_*`, `@pact-foundation/janus`, the Gradle group), the binaries (`janus`, `janus-engine`),
  the configuration file (`verifier.janus.yaml`), the environment-variable prefix (`JANUS_*`), the
  user cache directory, the WIT packages (`pact:janus-engine`, `pact:janus-component`), a release's
  asset names and the repository an SDK's pin names (`janus-engine-<triple>`, `janus-<triple>`,
  `janus-engine.wasm` and `sdks/engine-release.json`; S0.4, ADR 0028 decision 9), and the
  **persisted identifiers**, which are the ones a rename cannot simply
  replace because documents in brokers and registries already carry them: the contract format
  `janus-contract/1` and provider shape `janus-provider-shape/1` (contract-file spec), the OCI artifact
  and config media types `application/vnd.pact.janus.component.v1` (ADR 0021), and the broker's
  `specification` value (ADR 0011 decision 6, gate B). The rule for those is **dual spelling for one
  major version**: the renamed engine reads both and writes the new one, so a contract converted or
  recorded under the codename stays readable, and nothing published before the rename has to be
  republished. New persisted identifiers may be added; they follow the same rule when the rename comes.
  *Exit:* the inventory above is complete and kept in one document; a rehearsal script renames the
  codename to a placeholder across every surface and the whole test suite, both SDKs' conformance runs
  and the demo pass; CI runs the rehearsal on a schedule so drift is caught.
  *Done 2026-10-16.* The inventory is [`codename.md`](codename.md), and the decision is
  [ADR 0031](decisions/0031-rename-by-a-rehearsed-rewrite-and-read-persisted-identifiers-under-every-spelling.md).
  The rename is `.github/scripts/rename.sh <name>`. It rewrites `janus`, `Janus` and `JANUS` in every
  text file, the record included, and moves every path that contains it. It then fails unless the
  codename is left nowhere but the three exemptions: `CHANGELOG.md`, the earlier spellings, and the
  repository's own name, which is S0.7's. The persisted identifiers are `engine/kernel/src/persisted.rs`.
  Each is spelled once, as what it writes, and read under that spelling and every earlier one, which
  the script records in `persisted/earlier.rs` before it rewrites.
  The `Rename rehearsal` workflow runs weekly with a placeholder made from the run's number, and its
  first run passed by hand: 548 files rewritten and 182 paths moved in three seconds. Then, renamed,
  the workspace's clippy and its 680 tests passed, along with the third-party component, both SDK
  suites, 47 of 47 conformance cases in each language, the thinness audit, bindings matching the
  pipeline's own output, the protocol client and the demo. The TypeScript suite loaded a component
  built before the rename.
  With S0.5, stage 0a is done: every item but S0.6, which ADR 0027 decided, has met its exit, and
  v0.1.0 installs on three operating systems.
  What the exit did not foresee:
  - the plan named four persisted identifiers, and there are seven. A component built before a
    rename exports the old interface name, a provider's hook scripts call the library by the old
    global, and its verifier configuration names the old body format. All three are read back from
    something the engine did not write and cannot rewrite;
  - the rehearsal cannot catch a reader that compares a stored name against a literal, because the
    rename rewrites the literal with everything else and the reader passes. Review catches it, and
    CLAUDE.md now says where such a name belongs;
  - the placeholder cannot be written in the workflow, since the script refuses a name the
    repository already contains, and the workflow is in the repository. It is made from the run's
    number instead;
  - the new name has to be one lowercase word. A hyphenated name, or one of two words, needs a
    different spelling per surface and is a different rename. The inventory says so.
- **S0.6 Where the build happens** — decided, [ADR 0027](decisions/0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md).
  **In this repository, on `main`, hardening the prototype in place**, with §2's table as the
  inventory of what is rewritten. The engine, specs, CLI, corpora, conformance suite and checkers stay
  together permanently as the executable specification. `sdks/` is an incubator: the SDKs graduate
  into pact-js and pact-jvm at stage 2's exit (S2.9), as those packages' next major version, and
  S0.10–S0.12 make that split cheap now. If §7.2 answers "pact-reference", the move is a subtree of
  the permanent directories, not a rewrite.
- **S0.10 SDKs consume the engine by release** — **S**. Each SDK's test setup resolves a pinned,
  released `janus-engine` from S0.4's pipeline, verified by checksum (X.1), with `cargo build` kept as
  the developer fallback (`JANUS_ENGINE` already overrides). An SDK contributor needs no Rust toolchain.
  *Exit:* both SDK suites pass in a CI job with no Rust toolchain installed.
  *Done 2026-10-16.* CI's `sdks` job runs both suites on Linux, macOS and Windows through
  `.github/scripts/without-rust.sh`, which leaves every directory holding `cargo`, `rustc` or
  `rustup` off `PATH` and checks that none of them runs before it starts a suite. Main's engine can be ahead of the
  pinned release, so the engine there is this tree's, built by an `engine` job and handed over as a
  file: a change to the engine and an SDK can still land in one pull request. The release itself is
  resolved where nothing can have drifted from it, right after it is published. `release.yml` writes
  the pin, and both suites resolve the release through it with `JANUS_ENGINE_RELEASE=1` and no Rust,
  on x86_64 and aarch64 Linux, Apple silicon and Windows. The pin is then pushed as the `engine-pin`
  branch to open a pull request from, as `prepare-release.yml` pushes `release`. A plain local run
  still builds from the tree, and `JANUS_ENGINE_RELEASE=1` is the opt-in.
  The tool S0.4 owed is `tools/engine-pin`. It downloads a release's `SHA256SUMS`, writes nothing
  unless `gh attestation verify` passes on it, and writes `sdks/engine-release.json` from the digests
  in it. Run on v0.1.0, it wrote the five digests that had been copied by hand. On a rehearsal,
  `release.yml` checks that it reproduces the checked-in pin. The JVM resolver is `EngineRelease`, in
  the JVM SDK's tests: the TypeScript one's cases and cache, run by Gradle's `resolveEngine`. Gradle
  now chooses the engine the way the Vitest setup does, and runs cargo only when it builds from the
  tree. Before, it ran cargo even when `JANUS_ENGINE` named an engine.
  What the exit did not foresee:
  - one TypeScript test, the CSV consumer, builds a Rust component (`third-party/janus-csv`).
    `JANUS_CSV_COMPONENT` now names a `janus_csv.wasm` built elsewhere, and CI's `engine` job builds
    one;
  - GitHub's runners ship a Rust toolchain, and it cannot be removed the same way on each of them:
    `rustup self uninstall` works on Linux and Windows, and the macOS runners' rustup is Homebrew's,
    which refuses. So "no Rust toolchain installed" became "none reachable", made the same way on
    every runner. The check runs the tools rather than looking them up, because bash remembers where
    it last found a command, and the first attempt was fooled by a `rustup` it had just uninstalled;
  - the protocol client's setup asks cargo for the engine within a test hook's two minutes. It never
    built cold before, because the TypeScript suite had always built the engine first in the same
    job. It now gets a build step of its own;
  - the conformance checker finds the corpus by a path compiled into it, so it cannot be handed to
    another job as a binary. The SDK jobs upload their reports, and a `conformant` job with Rust checks
    each operating system's pair. The thinness check reads only the repository and moved to `checks`.
    Both are S0.11's to ship as binaries;
  - no runner resolves the x86_64 macOS engine, because `macos-latest` is Apple silicon;
  - X.1's logged `JANUS_ENGINE` override belongs to the SDKs' own runtime resolution, which they do
    not have yet: today only their tests resolve an engine.
- **S0.11 The corpora, the conformance suite and the checkers ship with the engine** — **S**. Every
  engine release carries `corpora/` and `conformance/` as a versioned artifact, and the checkers an
  SDK's CI runs (`tools/conformance`, `tools/thinness`, `tools/bindings`) as binaries, so a graduated
  SDK runs the same gates from another repository against a pinned engine version.
  *Exit:* a checkout containing only one SDK directory runs its conformance, thinness and bindings
  checks from the release artifacts alone, in CI.
  *Done 2026-10-16.* Every release carries `janus-sdk-gates-<triple>` for the five triples and
  `janus-spec.tar.gz`, which makes 17 files
  ([ADR 0030](decisions/0030-a-release-carries-the-sdk-gates-and-the-executable-specification.md),
  which extends ADR 0028 decision 9). The binary's subcommands are the three tools, whose commands
  now live in their libraries. The archive is the executable specification at its paths here: the
  corpora, the conformance suite, the behavioural specification, `sdks/bindings.json` and the schema
  sets it names, made by `git archive`. Each tool now takes `--spec <dir>`, a checkout or an
  unpacked archive, in place of the path compiled into it. The SDKs' drivers read `JANUS_SPEC` the
  same way, and each SDK keeps its own `thinness.json`.
  `release.yml`'s `sdk-gates` job is the exit. It checks out `sdks/typescript` or `sdks/jvm` and
  nothing else, takes the engine, the gates and the specification from the release's own files, and
  runs all three gates. `publish` needs it, and every rehearsal runs it on the files a release would
  publish. Rehearsed by hand first, with Rust hidden: the conformance suite, 47 of 47 cases in each
  language; thinness; and bindings regenerated with no difference. CI's `Change file` workflow now
  counts the gates' sources and the specification's files as shipped.
  What the exit did not foresee:
  - regenerating bindings needs the SDK's own generator: Node with `npm ci`, or a JDK with Gradle.
    The gates binary drives the generator and does not replace it, so "no Rust" is not "no tools".
    Staging is written under `--spec`, which has to be writable;
  - a sparse checkout has no root `.gitignore`, so the job diffs only the generated tree;
  - three things in a lone SDK still point outside it, and are S2.9's. The generated files' header
    says to regenerate with `cargo run -p pact_janus_bindings`, and changing it changes every
    generated file. The engine pin is `sdks/engine-release.json`, where ADR 0029 puts it in the SDK's
    own source. And the TypeScript CSV consumer test and the default conformance-report path reach
    into the repository; `JANUS_CSV_COMPONENT` and `JANUS_CONFORMANCE_REPORT` cover them for now.
- **S0.12 Prune the prototype** — **S**. Spike code is deleted and each `FINDINGS.md` kept, in place,
  so ADR links hold; the phase reports and the project plan move under `Documentation/prototype/`,
  with links updated; the charter and the decision log stay where they are. The README describes the
  real build and points at the prototype's record.
  *Exit:* no code under `spikes/`; every link in `Documentation/` resolves; CI green.
  *Done 2026-10-11.* Both halves of the exit are CI steps now: `tools/doc-links` checks every relative
  link in every Markdown file in the repository, headings included, and a second step fails if
  `spikes/` holds anything but Markdown. The record is indexed at
  [`prototype/README.md`](prototype/README.md); `b8d5010` is the last commit with spike code in it.
  Two things went with the code. The `spike-8-3` CI job was the only one that ran on Windows, so
  until S0.2 lands nothing does. And spike 8.3's loader was the only thing that could load a
  `subprocess` component, so that source is specified and unloadable until S5.5.
- **S0.13 A core action is reached only by the engine's own compilers** — **S**. Found while landing
  S0.1, and in neither the findings list nor the earlier revisions. Two defects, one cause: nothing
  stood between a document somebody else wrote and the interpreter's dispatch table.
  A **shape** may name an operator in any namespace, and the shape compiler turns a namespaced operator
  into the action of the same name. Spelled in a namespace the plan grammar reserves
  (`"shape": "flow:if"`, `"shape": "legacy:only-entries"`), that is a core action, handed the wrong
  arguments: some accept any value, some give verdicts that mean nothing, and two take the process down.
  The reserved namespaces are no component's (S0.1), so such an operator can never be resolved, and the
  shape language now says so: it is `interaction-invalid`, naming the operator.
  The **interpreter** reads an action's children by position and never checked there were enough. A
  component's fragment is validated for the names it uses and not for their arguments, so a fragment
  could do the same. The plan grammar now gives each core action the least number of children it
  takes; a fragment with fewer is refused at load, and the interpreter answers a short node with an
  `error` result rather than a panic, whoever built the plan.
  The specifications change first, and the corpus format gains a way to say "this input is refused",
  which it could not.
  *Exit:* a corpus case in which a shape naming an operator in each of the six reserved namespaces is
  refused, as `interaction-invalid`, naming it; a test that gives every core action in the table
  fewer children than it takes and gets an `error` result on the node each time, with no panic; a
  fragment with a short core action refused at load as `fragment-invalid`; no existing corpus case's
  result or snapshot changes.
  *Done 2026-10-11.* The case is `corpora/shapes/reserved-namespace-operator`, the first with
  `status: invalid`: the runner and the v1 case schema learned that a refused input has problems and
  no plan. The same refusal is tested where an interaction is added and where a contract is verified;
  there it fails the interaction as `contract-invalid` and nothing is sent to the provider. The
  least-children table is plan grammar §4.2, held in the kernel beside each action's name, and one
  test drives all 64 short forms of the 48 actions. A second test gives every action children of
  eleven kinds it was never meant to take, in three counts each, and nothing panics. A
  `flow:for-each` over an empty `splat` would have, and is an error result too. The other 22 corpus
  cases are byte for byte what they were.
  One inconsistency seen and left alone: the shape and plan specifications call a problem's location
  `problems[].path`, and the engine has always written `pointer`. The corpus case uses what the engine
  writes.

**Done when** S0.1–S0.6 and S0.10–S0.13 have their exits and a release from this repository is
installable on three operating systems. Item ids are identifiers, not an order: S0.10–S0.12 were added
by ADR 0027 after 0b's ids were taken, and S0.13 by what S0.1 found.

### Stage 0b: Foundations the community decides — **S**

Not expected before stage 1's exit, for the reason in §3's preamble, and nothing before stage 2 blocks
on it. The plan's assumptions until then: the work happens here (S0.6) and under the codename (S0.5).

- **S0.7 A home and owners** for the engine, the specifications and conformance sign-off (§7.2).
- **S0.8 The specifications published as drafts** for review, versioned from the start, at that home.
  The plan grammar is published as v1 (S0.1 already landed it).
- **S0.9 The name** (§7.1), which S2.7 then writes into every surface S0.5 inventoried, by the rehearsed
  change.

**Done when** the specs are open for community comment at their home, under their owners.

### Stage 1: A drop-in provider verifier — **XL**, as 1a (**L**) and 1b (**M**)

This is the first thing users get, and it delivers the RFC's first migration step: providers switch
verifiers at no cost. "At no cost" is measured, not asserted: S1.1 is built first, and every later
item in 1a is done when S1.1 agrees.

#### Stage 1a: the CLI verifier, for HTTP and message pacts, with a broker

- **S1.1 A differential verification harness and a fixture corpus of real pacts** — **M**. A tool
  that runs today's verifier (`pact_verifier_cli`) and `janus verify` on the same pacts against the
  same provider, and diffs the verdicts interaction by interaction. The fixture corpus starts with the
  sample provider's v3 pact and the pact-foundation example repositories' pacts, and grows with every
  pilot provider's. It is the test for principle 1, and it is what "exactly as today" means from here on.
  *Exit:* the harness runs in CI over the corpus and reports zero disagreements, or names each one with
  a reason (a known gap in §5, or a deliberate difference recorded as an ADR).
  *Done 2026-10-18* (`30e7234`, `feae5e0`). `tools/verifier-diff` runs `pact_verifier_cli`, pinned at
  1.3.5 in `tools/verifier-diff/pact-verifier.json`, and `janus verify` against a freshly started
  provider each, and CI's `verifier-diff` job runs it. Every disagreement is in
  `corpora/verifier/disagreements.json` with the item or ADR that accounts for it, and the run fails on
  one it does not list and on a listed one that has gone. The corpus started with the order-service's
  v3 pact and the pact-compatibility-suite's HTTP provider scenarios, which stood in for the example
  repositories' pacts, each with deterministic mutations of its responses; every later item in 1a added
  fixtures, 101 by the end of the stage. What the first run found became S1.18, and moved plain-text
  bodies into S1.6. Not yet in it: a pilot provider's pacts, which are the stage's exit.
- **S1.2 Where the broker client lives** — decision, ADR. The kernel knows no HTTP, so the broker
  client is not kernel code; but if it is CLI code, every provider integration in 1b and every SDK in
  stage 6 re-implements it, which the thinness audit measures. This plan recommends **protocol
  operations** (`broker/*`: fetch by selectors, publish results, publish a contract or a provider
  shape) implemented by a native-only built-in component, so every embedding gets one client and the
  WASM offline artifact answers `component-unavailable`.
  Decided in [ADR 0032](decisions/0032-speak-to-the-broker-through-protocol-operations-backed-by-a-native-host-capability.md):
  the client is a native host capability, registered as the hook implementations are, and
  verification fetches and publishes inside the run (a `broker` source and a `publish` option on
  `verification/verify`), with `broker/publish-contracts` for consumers. Engine-protocol spec §8.3
  and §8.7, `broker.schema.json`, and the `broker-verification.md` transcript; until S1.3 every
  engine answers them with `component-unavailable` naming `broker`.
  *Exit:* the ADR, and the operations in the engine-protocol spec with schemas and examples.
  *Done 2026-10-18* (`dbf92de`). The SDK bindings were regenerated for the new types, and the
  example checker validates `broker-verification.md`. S1.3 built the client on 2026-10-19.
- **S1.3 Broker integration** — **L**. Fetching pacts by consumer version selectors; pending and
  work-in-progress pacts; publishing verification results keyed per consumer/provider pair (finding
  10, option A: `pairs` in the run summary); `can-i-deploy` unchanged; a `janus publish` verb (broker
  notes §11) for contracts, and later provider shapes (S4.3); compression on the publish path
  (format review §8.2). It builds what S1.2 specified: the kernel's broker-client trait and the
  native crate that implements it, registered by both native binaries; per-pact pending status, the
  publishing link and the broker's interaction ids carried through the run; the `broker` capability;
  and the CLI's options for all of it, named in S1.13's table.
  How it is tested was settled before the build (2026-10-19), because no one source covers it. The
  published OpenAPI documents type shapes but not semantics, and are thinnest where the risk is; the
  broker pacts today's clients publish record what those clients send, not what a broker returns.
  So four layers, each catching what the others cannot (the fourth since dropped):
  1. **A real broker, with today's verifier beside us** — the gate. CI runs the Ruby broker
     (`pactfoundation/pact-broker`, pinned by digest) as a service, as the OCI tests run `registry:2`,
     and seeds it through its own API: pacts on branches and tags, deployments and releases recorded,
     a failing result so a pact is pending, a new branch so another is WIP. S1.1's harness then runs
     `pact_verifier_cli --broker-url` and `janus verify` against the same seeded broker, through a
     recording proxy, and compares three things: the pacts each fetched, with their pending and WIP
     flags and notices; the requests each sent; and the results each published, with the matrix
     after. A disagreement goes in the ledger with what accounts for it, as S1.1's do. The same job
     runs the broker behind basic auth and a bearer token, and fails if either credential appears in
     a frame, event, summary or log (ADR 0032 decision 5). A weekly run against the latest image
     catches the broker moving. CI's service containers are Linux-only, so this layer is too.
  2. **Recorded responses** — layer 1 offline, on all three systems. The client crate's tests replay
     responses recorded from the pinned broker; layer 1's job records them again and fails on any
     diff, as the bindings are regenerated. The paths a broker cannot be asked to take — a 401, a
     50x retried, a body that is not HAL, a base URL with a context path — are stub cases written by
     hand, from the list `pact_verifier`'s own broker tests cover.
  3. **A consumer pact of our own, verified.** The client crate's tests write a pact (`pact_consumer`)
     from the client to the provider `Pact Broker`, using the Ruby broker's provider-state names where
     one fits. It is verified in layer 1's job against the same broker, by today's verifier, each
     state a seeding through the broker's API. A pact nobody verifies is a mock that agrees with
     itself: `pact_verifier`'s broker pacts name the provider `PactBroker`, and Pact-JVM's pending and
     WIP interactions (`PactBrokerClientPactSpec`) use states the Ruby broker does not define. Those
     pacts are where ours takes its request bodies from, because what today's clients send is what
     brokers accept in production; what they expect back is not evidence. Proposing ours upstream,
     with the states it needs, is a follow-up, not the exit.
  4. **A schema lint** against PactFlow's OpenAPI document, fetched and pinned by digest, never
     committed. **Dropped (2026-10-19)**, once layers 1 to 3 were built against the real broker. What
     it was for is covered there: every request the client sends is either compared with today's
     verifier's (layer 1) or sent exactly to the pinned broker, which validates it (layer 3), and a
     misspelled selector is the user's, since the client passes selectors through as written. It
     also had gaps of its own: PactFlow's document omits fetching a pact and publishing results, and
     its licence meant fetching it rather than committing it. Given up: nothing tests PactFlow's own
     behaviour (its plan-limit 429, say); PactFlow runs the same broker beneath (2.122.0 on
     2026-10-19), so the OSS broker stays the reference.
  The publishing link (`pb:publish-verification-results`), which no published document describes,
  and what a selector selects are layer 1's alone.
  Layer 2 is built (2026-10-19): one scenario (two consumers publish, the provider fetches with
  pending and WIP, publishes, fetches again, and a republish is refused) recorded from the pinned
  broker into `engine/broker-client/tests/recorded/`, with the broker's database ids renumbered so
  a recording is the same file however often it is made, and the hand-written cases from
  `pact_verifier`'s list. Writing them found a difference: today's verifier fetches every link from
  the broker it was given, keeping only the link's path and adding a missing context path, so a
  broker behind a proxy that writes an internal host still works; the client now does the same.
  Layer 3 is built (2026-10-19): `engine/broker-client/tests/pact.rs` writes the client's pact with
  the provider `Pact Broker` (eleven interactions: the index; for-verification with a pending pact
  and with a WIP one; fetching each; the provider, its branch and tag; a verification result;
  publishing contracts, and a republish refused), between the Ruby broker's own Condor and Pricing
  Service with its state names, and CI verifies it against the pinned broker with today's verifier.
  Requests are exact and responses match by type, on only what the client reads. Proposing it
  upstream is still the follow-up.
  Compression, found while building `janus publish` (2026-10-19): the pinned broker (2.121.2) reads a
  gzipped body as JSON and answers 400, and no broker says it reads one, so the client compresses
  only when a broker says it can (RFC 7694: `Accept-Encoding` on a response; engine-protocol spec
  §8.7), and today every publication goes uncompressed. A reverse proxy's 1 MB cap (format review
  §8.2) is the deployment's to raise until the broker inflates request bodies, which is a change to
  propose upstream, not this item's exit.
  The credentials run is built (2026-10-19): `cli/tests/cli.rs` puts the pinned broker behind a door
  that demands basic credentials or a bearer token (the OSS broker has no bearer tokens, so the door
  is a proxy for both), and runs `janus publish` and `janus verify --publish` through it at `trace`,
  and with a wrong credential, failing if either appears in anything printed. It found two leaks
  before anything shipped: the engine's trace log of each frame repeated the descriptor's `auth`,
  and the HTTP library's trace dump repeated the `Authorization` header. The weekly run is the
  `Latest Pact Broker` workflow: every check above against `pactfoundation/pact-broker:latest`,
  with the harness's `--any-version` and the recording made again and compared except for its
  version line.
  *Exit:* S1.1's harness runs the fixture corpus fetched from a real broker, pending and WIP semantics
  included, and the broker's matrix shows the results per pair; and the client's consumer pact is
  verified by that broker.
  *Done 2026-10-19.* The harness's broker cases (six fixtures, and the compatibility suite's broker
  steps) are published to the pinned broker and fetched from it by both verifiers, pending and WIP
  included, and agree; what each run published is read back per pair, from each pact's latest
  verification result, which is what the matrix shows, rather than from `/matrix` itself. The rest of
  the corpus still runs from files, which tests nothing S1.3 added. The client's pact is verified by
  the pinned broker in CI and by the latest one weekly. Not foreseen: the schema lint was dropped
  (layer 4); the client's links are fetched from the broker the user named, as today's verifier does,
  found by layer 2; compression cannot be used against any broker today (pact_broker#1062,
  pact_broker-rs#11); the credentials run found two trace-level leaks; PactFlow answers a plan's
  limit with a 429 that no retry passes, so a 429 is retried only with `Retry-After`; and
  `pact_models` moved to 1.3.15 for its merge fix. Left out, each for when something needs it: the
  per-pact `PUT` publish for brokers before 2.86.0, `--merge` and the git-reading options of
  `pact-broker publish`, the HTTP client options in the broker descriptor (S1.5), proposing the
  client's pact upstream, and `janus publish` for provider shapes (S4.3).
- **S1.4 v3/v4 generators in verification** — **M**. The legacy path has no generator support:
  `upgrade` drops them with a `generator-dropped` finding, and verification never applies them.
  Today's verifiers apply `ProviderState` generators with values the state-change call returned,
  `MockServerURL`, and the value generators (random, date and time, UUID, regex) to request bodies,
  headers, paths and query strings. The shape language's `generator` member names a component; the
  v1–v4 generator vocabulary becomes one, applied by the legacy compiler.
  *Exit:* the generator cases from pact-reference's verifier tests pass in S1.1's harness, with a
  state-change response feeding a `ProviderState` generator end to end.
  *Done 2026-10-20* ([ADR 0034](decisions/0034-apply-a-pacts-request-generators-through-a-generator-component-fed-by-state-values.md)).
  The vocabulary is the generator component `pact`, built into the kernel behind `generator/generate`,
  producing values with `pact_models` as today's verifier does. The legacy path generates the request's
  path, headers, query and JSON body after state setup and before `before-request`; response
  generators are not applied, as they are not today. A `state-setup` hook result carries `values`, and
  `pact-state-change` reads a JSON object reply as them, so a state endpoint written for today's
  verifiers feeds `${id}` unchanged. S1.1's corpus has four `generators/` fixtures, all agreeing with
  today's verifier: pact-reference's one generator case (issue #441, a state parameter into the path),
  a state-change reply into a path and a header, every value generator from the compatibility suite's
  fixtures in a body and a random one in a header and a query, and a `ProviderState` expression with
  nothing to read. Run against `janus` from before this, every one of them but the last disagreed.
  The harness's routes gained `patterns`, recognising a generated value by its form, and its state
  callback a `values` answer. Not foreseen: a generator that produces nothing keeps the recorded
  value, as today, and is now reported as a `generator-failed` warning; a `pact-state-change` reply
  that is not JSON is `ok` (today's reading) where it was a hook failure; and `verification/warning`,
  emitted since the prototype, had no row in the protocol spec's event table, and now has one. Left
  out: generators for contracts, which `upgrade` still drops (S1.19), and for XML and form bodies,
  which arrive with S1.21's and S1.22's content components and warn until then.
- **S1.5 The HTTP component's client half, rewritten** — **M**. Async and thread-free (the same
  executor seam S2.1 uses). TLS with custom CA bundles, client certificates and an insecure mode;
  HTTP and HTTPS proxies; request timeouts; HTTP/1.1 and HTTP/2; today's `--request-timeout`,
  `--custom-header` and base-path options. None of this exists in the prototype.
  *Exit:* a verification against a TLS provider with a client certificate behind a proxy, in CI; and
  S1.13's table has a `janus` column for every transport flag.
  *Done 2026-10-21* ([ADR 0035](decisions/0035-reach-providers-and-brokers-through-one-async-http-client-configured-by-one-document.md)).
  One client, `engine/http-client`, is what the HTTP transport's drive role and the broker client
  send through. It is today's verifier's stack (reqwest, rustls on ring, the platform verifier),
  already in the tree through `pact_models`. It runs on a current-thread runtime with names
  resolved inside the request, so it starts no thread; a Linux test counts the process's threads
  around a request. One document configures it, the HTTP client options (component-interfaces spec
  §5.6, `http-transport.schema.json`): TLS roots, a client certificate and an insecure mode;
  proxies (the environment's by default, one named, or none); request and connect timeouts; HTTP/1.1,
  HTTP/2 or negotiated; retries. It is the drive options' `client` and the broker descriptor's. The
  drive options add `base-url` (whose path is the base path) and `headers`. `janus verify` takes
  today's `--base-path`, `--header`, `--request-timeout` and `--disable-ssl-verification`, with
  their environment variables, and adds `--ca-cert`, `--client-cert`/`--client-key`, `--proxy`,
  `--no-proxy`, `--connect-timeout` and `--http-version`. The exit's verification is
  `cli/tests/cli.rs`: a TLS provider demanding a client certificate, through a proxy, at `trace`,
  with neither the key nor the header's token printed. It runs on all three systems. S1.13's table
  is `Documentation/verifier-migration.md`, with every transport option of both of today's
  verifiers. S1.1's corpus has six `connection/` fixtures. Five agree with today's verifier, and
  the sixth is a deliberate difference in the ledger. The whole corpus, broker cases included,
  changed no verdict. Not foreseen: the prototype's client asked providers for gzip and trusted its
  own bundled roots, both unlike today's verifier, and both now as it does. Today's `--header`
  replaces a pact's header only when the names are written in the same case, which Janus does not
  copy (`connection/header-case`, ADR 0035). A transport failure's variant error was not the
  protocol's `component-failed`, and had no message, so `janus verify` printed only the code; it
  now says why. The kernel's fixed 30 s per request became the transport's 5 s, today's default.
  Left out: the `http` hook, still on its own client (S1.9); flags for a broker's TLS, and today's
  `--hostname`/`--port`/`--transport` spellings (S1.13); the server half (S2.1). HTTP/2 is tested
  with prior knowledge in the clear and by what ALPN offers over TLS; no test provider answers in
  HTTP/2 over TLS.
- **S1.6 Plain-text and binary bodies** — **S**. The first of the body kinds a JSON-only engine
  lacks, and the two that need no document structure. S1.1's first run found both: a `text/plain`
  body is `component-unavailable`, and a binary one (`image/jpeg` in a v1 pact) is refused as
  `contract-invalid`. A plain-text content component decodes a `text/*` body the JSON component does
  not claim into a string, compared as today's verifier compares text: by equality, or by the rules
  on `$`. A body whose content type no component claims is compared as bytes, as today. This settles
  how a body that is not JSON reaches the legacy compiler, which S1.21 to S1.23 reuse.
  The body kinds were one item, S1.6, until 2026-10-21. It was split by what each kind needs:
  - text and binary need nothing new in the document model, so they come first (this item);
  - form and XML both need member order and the legacy compiler retyped (S1.20), then a component
    each (S1.21, S1.22);
  - multipart compares each part by its own content type, so it comes last (S1.23).

  Measuring before the split found that the 158 skipped pact-specification cases are 156 XML ones
  and two whose `janus:skip` blames unanchored regexes, which S1.18 anchored; both pass without it.
  *Exit:* S1.1's ledger entries for `compatibility-suite/v1/15-response-with-plain-text-body-positive-case`
  and `…/21-response-with-binary-body-positive-case` gone; corpus cases for a text body and a binary
  body, matching and not; and the two `plain text regex matching that does not match` fixtures
  without `janus:skip`.
  *Done 2026-10-21* ([ADR 0036](decisions/0036-read-text-bodies-through-a-text-component-and-unclaimed-bodies-as-bytes.md)).
  A built-in `text` content component, `engine/component-text`, decodes `text/*` as UTF-8 and encodes
  a string back. Every embedding registers it after JSON, and `engine/hello` lists it. Octets no
  component claims are now bytes rather than absent (component-interfaces spec §6.1). The legacy
  layer reads a v1–v4 body by the pact's content type, as today's verifier picks its matcher: JSON is
  a document, a binary type is bytes, any other text is a string. XML, form and multipart are still
  refused, until S1.21 to S1.23. A text or bytes body compiles to one value at `$`: the rules there,
  or equality. A reply's body is decoded as the pact's type. When the pact names no `Content-Type`
  header, a new legacy action, `legacy:body-type`, fails a reply whose type does not agree, which is
  today's check before a body is compared. The four ledger entries are gone. Six new `bodies/`
  fixtures agree with today's verifier, mutations included: a reply with no `Content-Type`, one
  relabelled, a text regex and an octet stream. The whole corpus is 326 verdicts: 312 agree and 14
  are known. Five corpus cases cover text and binary bodies, matching and not, and a regex on text.
  A binary case's values carry bytes through the corpus format's new `encoded` (plan-grammar spec
  §6.1). The two regex cases run without `janus:skip`, so the legacy harness is 585 of 585, with
  156 skipped, all XML. Not foreseen: the harness's mutations relabel each reply's content type, and
  today's verifier fails every one on the type, so agreement had to be checked rather than
  approximated. `explain` now shows that check in a JSON pact with no `Content-Type` header. A bytes
  mismatch of equal length said nothing, so it now names the first byte that differs. Left out:
  `janus upgrade` still asserts nothing about a body that is not JSON (S1.25); `match:content-type`
  on a binary body still has no detector in verification (S1.10); charsets other than UTF-8 (S6.5).
- **S1.7 Message pact verification** — **L**. Verifying v3 message pacts and v4 message and
  synchronous-message interactions, which pact-jvm users have in numbers. First the kernel's
  `request`/`response` part names and its HTTP 500 mismatch reply go (kernel-boundary review 8, 9):
  the transport binding says which part is inbound and which the answer, and a mismatch is a `dispose`
  with a `reject` disposition. Then a message transport, and the `produce-message` and
  `consume-message` hooks spike 1.5 and design 2.7 specified, hardened as the way a provider's message
  producer is invoked. Consumer-side message interactions are S2.12 (moved from S6.2).
  *Exit:* corpus cases for message interactions; pact-jvm's and pact-js's message provider examples
  verify identically in S1.1.
  *Done 2026-10-23* ([ADR 0046](decisions/0046-ask-a-provider-for-a-message-through-produce-message-and-let-the-transport-name-its-parts.md)).
  A transport names its own parts: its contribution declares `exchange-parts`, HTTP's `request` and
  `response`, and the kernel spells none. A served request that does not match is disposed of as
  `reject` with its mismatches, which the HTTP transport answers with the 500 the kernel used to write.
  `declared_transport.rs`'s line transport now uses parts of its own, so both findings have a test. A
  v1–v4 message is one replay that drives no transport: its `produce-message` hooks produce a `message`
  part (`metadata`, `body`), compared as today's verifier compares a message, with a new legacy action,
  `legacy:message-type`, for its stricter content-type check. The `http` hook gained `format:
  pact-message`, today's POST and reply. Not foreseen: today's verifier routes a message by
  `--transports`, with a fallback to the provider URL that hook selectors cannot express. So `janus
  verify` takes `--transports`, and the hook's `transports` member applies today's rule. When the
  configuration names no producer, `janus verify` adds one, so a provider that verifies messages today
  needs no configuration; a message no hook produces fails as `component-unavailable` naming
  `hook/produce-message`. Not foreseen either: a v4
  message's `content` rules are `pact_models`' `body` category, so pact-jvm's `body` and pact-js's
  `content` are the same rules. S1.1's corpus has `messages/`: pact-js's example, three pact-jvm
  pacts (v3, v4 with metadata rules, a synchronous Kafka request), a pact mixing HTTP and a message,
  all mutated, and the compatibility suite's V3 and V4 message provider scenarios, imported as its
  harness builds them (19 more, the one `@wip` skipped). Every verdict agrees but `messages/error-status`:
  today's verifier reads an asynchronous message from a 500 and passes, Janus fails it, deliberately.
  The whole corpus is 1124 verdicts over 538 cases: 1110 agree and 14 are known. Four corpus cases
  cover messages. Left out: `janus upgrade` still drops
  a message (S2.12); provider-side `consume-message`, which today's verifier does not have; a transport
  for a real broker (S6.3).
- **S1.8 Plugin-backed v4 interactions are refused by name** — **S**. A v4 pact whose interaction
  requires a pact-plugins plugin (protobuf, gRPC, Avro, CSV) cannot verify "exactly as today" until the
  bridge (S5.2). Until then the verifier fails that interaction before anything runs, as
  `component-unavailable` naming the plugin, and the run summary counts it, so a mixed pact is not
  silently half-verified.
  *Exit:* a conformance and corpus case per plugin-bearing interaction kind.
  *Done 2026-10-23* ([ADR 0045](decisions/0045-refuse-an-interaction-that-needs-a-pact-plugin-by-name-and-verify-the-rest.md)).
  An interaction needs a plugin when its `pluginConfiguration` names one, which every CSV, JWT,
  protobuf, gRPC, JSON-RPC and Avro example does. Not foreseen: a plugin that contributes only a
  matcher (pact-plugins' `creditcard`) is named in the pact's metadata alone, so an interaction using
  a rule `pact_models` reads as a plugin's needs every plugin the pact names. Before this, a CSV
  interaction verified with its body compared as text, and a gRPC or Avro one was skipped without a
  word. Now each is `failed` with `component-unavailable` naming `pact-plugin/<name>`, before any
  state or request, and the rest of the pact verifies. Today's verifier refuses the whole run when it
  cannot load a plugin, and the migration note says so. `janus upgrade` drops such an interaction
  with an `interaction-dropped` finding naming the plugin, and `janus explain` refuses it. The exit
  changed in two ways. There is no conformance case, because the conformance suite has no provider
  side until S1.14. There is no S1.1 fixture either: today's verifier installs a missing plugin from
  the plugin index (it did, into an empty `PACT_PLUGIN_DIR`), so a fixture would download plugin
  binaries on every CI run. The refusal is tested offline instead, per kind (HTTP, gRPC, an async
  message, a matcher-only plugin), in `engine/kernel/tests/legacy_verification.rs`, `legacy_pact.rs`
  and `upgrade.rs`, and in two `cli/tests/cmd/` cases. The corpus format has no refusal of this kind:
  its one refusal is an invalid document.
- **S1.9 Hooks in place of request filters and state-change callbacks** — **M**. The prototype's
  hooks, hardened: the hooks host's credential redaction reviewed for production, script and `exec`
  hook timeouts and resource limits enforced, and a migration note for each verifier option they
  replace (S1.13).
  S1.1 found that the two treat a failing state-change call differently. Today's verifier retries a
  state call that gets a 5xx, 408 or 429, eight times, waiting 500 ms and doubling each time (over
  two minutes in all), and fails the interaction only then; any other status fails at once. Nothing
  sets the count: `pact_verifier_cli` and the FFI both build the state executor with its default
  (`HttpRequestProviderStateExecutor`, `retries: 8`), and `--retries` reaches broker requests only.
  An environment override, `PACT_PROVIDER_STATE_CHANGE_RETRIES`, is proposed upstream, so the FFI
  need not change. The `http` hook does not retry at all, so a state endpoint that fails once while
  it warms up passes today and fails under Janus (`state-callbacks/fails-once` in S1.1's ledger).
  The recommendation: an `http` hook takes a retry count with today's rule (the same statuses, the
  same backoff), and a `state-setup` hook defaults to today's eight, so a provider moving over keeps
  what it had. The default is the decision.
  S1.5 found two more. The `http` hook is still on its own client (`ureq`), so it cannot reach a
  state endpoint behind the provider's mutual TLS or private CA. It moves onto `engine/http-client`,
  and an `http` hook entry takes a `client` member, the HTTP client options (ADR 0035). And the
  engine's `trace` log of each frame repeats a hook entry's `config` and its `run.headers` and
  `run.env`, which §7.3 says appear nowhere. The frame redaction (`loggable` in the protocol
  dispatcher) must cover them as it covers a broker's `auth`.
  *Exit:* every state-change and request-filter option in S1.13's table maps to a hook, and the
  redaction rules (lifecycle-hooks spec §7.3) have a test per secret-bearing context member.
  *Done 2026-10-23* ([ADR 0044](decisions/0044-reach-a-hook-endpoint-as-a-provider-is-and-try-a-state-call-three-times.md)).
  The `http` hook sends through `engine/http-client` and takes a `client` member, so a state endpoint
  behind mutual TLS is reached as the provider is. The default is not today's eight: that count came
  with the broker's retries in May 2026 (`c98502f6`), not from a decision about state calls. A state
  call is tried three times, after a 5xx, 408 or 429, waiting 100 ms and then 1 s, which is the 2022
  design (#197). `timeout-ms` bounds each attempt. `state-callbacks/fails-once` now agrees, and its two
  ledger entries are gone: the harness reads 782 verdicts, 770 agreeing and 12 known.
  `format: pact-state-change-query` is today's `--state-change-as-query`. The migration table has a
  row for each state-change option of both CLIs, `--custom-middleware`, and the in-test request
  filters and state handlers, which S1.15 serves as loopback hooks. Redaction, reviewed surface by
  surface: renderings and reports already left out `config`, `env` and `headers`. Two leaks are fixed:
  the `trace` frame log repeated all three, and a failing `http` hook's message repeated its URL's user
  information. Tests cover each secret-bearing member across events, the hook report, the summary,
  frames and the binary's own `trace` output. An `exec` deadline now ends the process group (Unix,
  through `rustix`, with no `unsafe`) or tree (`taskkill /T` on Windows), and so does a command that
  exits while a child it started holds its output. A script's memory (64 MiB) and stack (256 KiB) are
  bounded, with a test each, which closes X.2. Not foreseen: rquickjs already capped the stack at
  256 KiB, unstated, and its memory limit is silently ignored under its custom-allocator features,
  which the kernel does not enable. Left out: registry credentials, X.3's other half, are now S1.27,
  and the built-in OAuth2 hook component still has its own client.
- **S1.10 `match:content-type` in live runs** — **S**. The exchange and verification paths execute
  with no content detector (third-party component report §4); the single `ContentDetector` slot
  becomes a lookup over the session's `ContentRegistry`.
  *Exit:* `corpora/shapes/content-type` runs through `janus verify`, not only `tools/corpus`.
  *Done 2026-10-25*, as [ADR 0049](decisions/0049-match-a-content-type-against-the-arrivals-own-octets-and-labels.md)
  decides it. The detector is the session's content registry, through one adapter the live paths and the
  corpus runner share, and the JSON component has no detector of its own. Not foreseen: by the time a
  plan resolves a body it has been decoded, so the detector is told the path, and a whole slot is read
  from the arrival's own parts. On a contract, a declared or labelled type is the type and detection
  only resolves its absence, as component-interfaces spec §6.5 requires. A v1–v4 `contentType` matcher
  sniffs the octets, as today. `cli/tests/cli.rs` runs the corpus case's shape through `janus verify`.
  Nothing built in detects a binary type yet, which no fixture needs.
- **S1.11 The legacy compiler behind a marked boundary** — **S**. Kernel-boundary review findings 3
  and 6: `plan::legacy` and `legacy_pact` move into their own crate (or a submodule whose `mod.rs`
  states the exception), so "the kernel knows nothing about HTTP or JSON" is checkable by reading the
  module tree.
  *Exit:* the kernel crate has no `pact_models::v4::http_parts` import outside that boundary, and a CI
  grep says so.
  *Done 2026-10-21.* The boundary is a module, `engine/kernel/src/legacy/`, whose `mod.rs` states the
  exception. A crate would have needed the kernel, and the kernel it: the compiler builds the
  kernel's plan nodes, and the verification path calls the compiler. It holds `pact`, the reader (was
  `legacy_pact.rs`); `compile`, the matching-rule compiler (was `plan/legacy.rs`); and `upgrade`, which
  was `upgrade.rs`, since converting a v1–v4 pact needs the same knowledge. The check is
  `engine/kernel/tests/boundary.rs`, part of `cargo test` on all three systems, and stricter than the
  exit asked. Outside `legacy/`, any `pact_models` use fails it unless its list allows it, and the list
  has two entries, neither HTTP nor a pact document: the generator vocabulary of the built-in `pact`
  generator component, and the `datetime` operator's format check. Not foreseen: S1.4 had put a
  `pact_models` request in the verification path, to apply its generators once states were set up. It
  is now an opaque `legacy::pact::RequestTemplate`. No behaviour changed, and nothing an engine pin sees.
- **S1.12 Two protocol gaps `explain` hit** — **S**. Matching captured values becomes a protocol
  operation (finding 31), and `explain` loads the components a run would (finding 23), so what it
  prints is the plan `verify` runs.
  *Exit:* the protocol-level test client exercises both; `janus explain --executed` on a CSV
  interaction prints the fragment.
  *Done 2026-10-25*, as [ADR 0050](decisions/0050-explain-compiles-what-a-run-compiles-and-runs-captured-values.md)
  decides it. `verification/explain` takes `components`, resolved and checked as a run's are, and
  `values`, which it runs with the run's content detection and contributed actions, returning
  `executed`. `janus explain --config` reads a configuration's components, and `--executed` sends
  its values, so the CLI no longer runs a plan through the kernel's API. Not foreseen: `explain`
  rebuilt a contract's specification without its `content-types`, so no fragment could have been
  found. And an interaction no loaded component can carry is now refused, as a run refuses it, where
  `explain` used to print a generic plan. The protocol client's `explain.test.ts` declares the CSV
  component and runs `csv:integer`; CI's `sdk-tooling` job now builds the component for it.
- **S1.13 Flag parity with today's verifier CLI** — **S**, but it gates the stage. A table with a row
  per `pact_verifier_cli` and `pact-provider-verifier` option: the `janus` option, the hook, or
  "dropped, because". The table is the migration note for providers:
  [`verifier-migration.md`](verifier-migration.md), whose provider-connection rows S1.5 filled. Behaviour with no flag gets a
  row too, where a provider relies on it: today's verifier retries a failed state call eight times
  and nothing on its command line changes that (S1.9). The `--filter-*` options are filtered runs as
  [ADR 0041](decisions/0041-refuse-a-filter-that-names-no-recorded-variant-and-report-a-narrowed-run-as-filtered.md)
  decides them (S1.17): a filter that matches nothing is refused, where today's verifiers pass it, and
  a narrowed pact is not published, where `pact_verifier_cli` publishes it. Their rows carry the ADR.
  *Exit:* every row filled; no "dropped" row without a reason a pilot provider accepted.
  *Built 2026-10-25*, as
  [ADR 0053](decisions/0053-take-todays-verifier-options-where-they-mean-what-they-did.md) decides;
  the exit's second half waits on pilot providers. Every row is filled, for `pact_verifier_cli` 1.3.5
  and the Ruby verifier. `janus verify` takes today's long spellings and variables where they mean
  what they did, with the Ruby verifier's as aliases. Today's state-change options write the hooks.
  The `--filter-*` options are `options.filter`, applied in the engine, and pacts by URL
  (`--url`, `--webhook-callback-url`) a `urls` source, fetched and published through the broker
  client. `--exit-on-first-error` is `stop-on-first-failure`, and `--consumer-version-tags`,
  `--retries`, `--ignore-no-pacts-error` and `--no-colour` map onto what exists. The table's
  [Dropped and not taken](verifier-migration.md#dropped-and-not-taken) lists what a pilot must
  accept: today's report formats, the log layouts, `--last-failed`, and the Ruby verifier's options
  that read git, wait, or load Ruby. S1.1's harness compares the filters (`corpora/verifier/filters/`)
  and the webhook flow (`broker/webhook-callback-url`) against today's verifier, so a fixture can pass
  the same options to both. Not foreseen: the harness matched today's report to interactions by
  description alone, so a filtered consumer's interactions took another's results; and today's
  verifier stops at a pending failure, which `janus verify` does not, since it fails nothing.
- **S1.17 A filtered run never reads as a pass** — **S**. Found while rebuilding the CLI before stage
  1a, and in neither the findings list nor the earlier revisions. `janus verify --variant <id>` with an
  id no source records replays nothing, and reports `VERIFIED: 0 verified, 0 failed, 0
  state-unavailable, 2 skipped` with exit 0: the run summary's status is `verified` whenever nothing
  failed (`summary()` in `engine/kernel/src/protocol/verification.rs`). Variant-semantics spec §5.1
  says a verifier "MUST report a filtered run as filtered — a partial run is not a pass". The run is
  reported as filtered (`filtered: true`, and a line in the text), but its status and exit code still
  say pass, so a mistyped id looks exactly like a narrowed run that passed. The verdict is also given
  twice with two answers: `subsumption/decide` already treats a filtered run as a warning
  (`verification-filtered`, engine-protocol spec §8.6), while `verify` treats it as verified. And S1.3
  makes this worse: a run's results get published to a broker, and a filtered run must never be
  published as a pass. Two decisions, both in the variant-semantics spec:
  a filter naming an id that no source records is refused before the run starts, naming the id. That
  is the author's typo, caught where they can fix it, as §6.5 does for bindings. And a filtered run
  that verified everything it replayed carries a status other than `verified`, which the summary, the
  CLI's exit code, `subsumption/decide` and S1.3's publishing all read the same way. S1.13 records
  what today's verifiers do when a `--filter-*` option matches nothing, and S1.1 shows whether the two
  agree, or names the difference in an ADR.
  *Exit:* a corpus or conformance case for an unknown id and one for a filtered run; the snapshot in
  `cli/tests/cli.rs` (`a_filtered_run_says_so_in_its_summary`) changes with them; and a filtered run's
  verification result is never published as a success.
  *Done 2026-10-23* ([ADR 0041](decisions/0041-refuse-a-filter-that-names-no-recorded-variant-and-report-a-narrowed-run-as-filtered.md)).
  A filter naming an id no document records is `variant-not-found`, naming the id and the ids the
  documents do record. For files `verify` refuses it, and `janus verify` exits 2. For a broker, the run
  ends right after `verification/fetched`. A run is filtered when its filter left out a recorded
  variant, as pact-jvm judges it, and then its status is `filtered`, as is each `pairs` entry it
  narrowed. A narrowed pact is not published (`outcome: skipped`, `reason: filtered`), which is
  pact-jvm's behaviour; `pact_verifier_cli` 1.3.5 publishes it as a success, and passes a filter
  that matches nothing with exit 0. `subsumption/decide` now warns per pair. The snapshot became
  `a_variant_no_document_records_is_refused` and `a_filtered_run_says_so_in_its_status_and_its_summary`.
  Not foreseen: the exit asked for the CLI's exit code to read a filtered run as not a pass, and it
  exits 0. It did what it was asked, both of today's verifiers exit 0, and the cases that matter are
  covered by the refusal and by publishing (ADR 0041 decision 5). No corpus or conformance case could
  hold either case: `corpora/` holds compiled plans, and `conformance/` has no provider side until
  S1.14, which gains them. They are protocol-level tests in `engine/kernel/tests/verification.rs`
  and `broker.rs`. S1.1 cannot compare a filtered run until `janus verify` takes the `--filter-*`
  options (S1.13), whose rows carry ADR 0041.

- **S1.18 A regex in a v1–v4 pact matches the whole value, as it does today** — **S**, decided.
  Found by S1.1's first run. The shape-language spec has `regex` match *anywhere* in a string, "exactly
  as v1–v4 pacts behave" (shape-language spec §4.2), and the plan grammar lets one `match:regex` serve
  both compilers on that basis (plan-grammar spec §4.4). The premise is wrong. pact-reference's native
  builds match with Oniguruma's `is_match`, which requires the whole string to match (only its WASM
  build searches), and pact-jvm uses Kotlin's `String.matches`, which does the same. So
  `\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z` accepts `2026-07-30T09:00:00Z-changed` under Janus and
  refuses it today, and every legacy or upgraded pact with an unanchored pattern accepts more than it
  does now. Decided (2026-10-18): the legacy compiler emits the pattern anchored (`^(?:…)$`), so every
  v1–v4 verdict is today's; `janus upgrade` writes the anchored form, so an upgraded contract keeps the
  pact's verdicts; and the shape language keeps its own rule, matching anywhere with explicit anchors,
  with §4.2's rationale corrected now that it cannot rest on what v1–v4 do.
  *Exit:* shape-language spec §4.2 and plan-grammar spec §4.4 say so; corpus cases for an unanchored
  pattern in a v3 pact and in the contract it upgrades into; and S1.1's ledger entry for
  `order-service/mutations/0/0/body/$.shippedAt/same-type` gone.
  *Done 2026-10-18* (`178cb64`). The legacy compiler always emits a pact's pattern as `^(?:…)$`, even
  one that looks anchored, since `^a|b$` matches `xb`; one function says so (`anchored_pattern`, in
  `engine/kernel/src/legacy/compile.rs` since S1.11). `janus upgrade` writes the anchored form, and a
  shape's own `regex` still matches anywhere. Shape-language §4.2, plan-grammar §4.4 and contract-file
  §8.2 say so, and the corpus cases are `legacy/v3-regex-whole-value` and
  `legacy/upgrade-regex-anchored`; no other verdict in the corpus moved. Not foreseen: the
  repeated-header disagreement (S3.3) moved from the negative case to the positive one, since the
  header's list is now judged as one whole value. The ledger says so.

- **S1.19 Generators in contracts** — **M**. S1.4 applies a v1–v4 pact's request generators, and
  `janus upgrade` still drops them (`generator-dropped`), so a pact with a `ProviderState` path
  verifies as today and the contract it upgrades into replays the recorded path. The shape language
  reserves a `generator` member naming a component (shape-language spec §3.4), and S1.4 built the
  component: `upgrade` writes a v1–v4 generator onto the slot's shape, naming `pact:<type>` and its
  configuration, verification applies a contract's request generators as the legacy path does,
  and the mock applies response generators when it serves (variant-semantics spec §5.2's replay by
  example gains its exception, and S2.3's fresh-per-exchange question is answered with it). Design
  first: the `generator` member's form, and whether a generated slot's recorded value is still the
  variant's evidence.
  *Exit:* an upgraded pact with request generators verifies as the pact does in S1.1's harness, with
  no `generator-dropped` left for the vocabulary `pact` provides; corpus cases for a generated
  request slot and a generated response slot; and a consumer conformance case for a served
  generated value.
  *Done 2026-10-25*, as [ADR 0048](decisions/0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md)
  decides it, with the conformance case moved to S3.6: no DSL can attach a generator yet, and adding
  one is a behavioural-specification change for both SDKs. A shape's `generator` is `{name, config}`,
  and the example is still what a contract records, since a contract's identity is its content. A
  verifier fills a contract's request after state setup, and a mock its reply on every exchange, which
  answers S2.3's question. `generator/generate`'s context gains `side`. The harness half of the exit
  became a column for every fixture: S1.1's harness upgrades each case's pacts and verifies the
  contracts too, against `corpora/verifier/upgrade-disagreements.json`. 749 of 765 verdicts agree,
  and each of the other 16 has a reason: the header narrowing (S3.4), `contains` (ADR 0047), a
  pending interaction (S1.28, new), and an XML body written in other bytes. Not foreseen: that column
  found S1.25's conversion decoding an unlabelled JSON reply as bytes (JSON bodies now declare their
  type), and `eachKey` and `eachValue` on a list converted against their own rules.
- **S1.20 Member order in the document model, and the legacy body compiler retyped** — **M**. The
  shared prerequisite for form and XML bodies (S1.21, S1.22), split from S1.6. The document model
  loses member order (finding 11, formerly stage 5), though XML children and form fields are ordered.
  So order is kept through decode, the plan and encode; the third-party CSV component's mock serves
  columns alphabetically today (third-party component report item 10). And the legacy compiler
  walks a body as `serde_json::Value` (kernel-boundary review finding 5, closed on the premise that
  no v1–v4 pact body is non-JSON, which XML bodies disprove), so a content component's decoded
  document cannot reach it. It compiles over the document model instead. No verdict should move;
  the corpus and S1.1's ledger staying as they are is the evidence. It rewrites the code S1.11 moves
  behind a marked boundary, so S1.11 comes first. Since S1.6 the compiler's body is a `LegacyBody`,
  whose `Bytes` case becomes the document model's bytes here.
  *Exit:* the legacy compiler's body entry takes the document model, with no `serde_json::Value` in
  its walk; `corpora/` and S1.1's ledger unchanged by it; and a corpus case in which order is
  observable, the CSV component serving columns in the order its contract declares them.
  *Done 2026-10-22* ([ADR 0037](decisions/0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md)).
  Order is carried, never compared. An object's members keep the order they arrived in, through
  decode, plans, generation and encode: `serde_json`'s `preserve_order` is on, and the runtime value's
  objects and an `object` shape's `members` are insertion-ordered. Two objects with the same members
  are equal in any order, and whatever decides by members walks them by name: plans, the variant
  space, subsumption, and the v1–v4 compiler. A mock serves members as the shape declares them, so
  the CSV component's columns come out as the consumer wrote them. Its host test and the TypeScript
  SDK's CSV consumer now check the order. The legacy compiler's body is `LegacyBody::Document`, a
  runtime value, and its `Bytes` case is the model's bytes. S1.1's harness is unchanged: 326
  verdicts, 312 agree and 14 are known. No plan and no result in `corpora/` moved. The exit's
  "unchanged" held for verdicts but not for snapshots: five `executed.txt` files print a captured body
  in the order the case wrote it, not sorted. A new case, `shapes/member-order`, compares an example
  and a body that hold the same members in other orders. Not foreseen: a contract's canonical bytes
  had relied on sorted maps, so with order kept, every contract would have changed and then varied
  with the SDK that wrote it. The writer now sorts the records and a shape's own members, and keeps
  order only in an `object` shape's `members` and in documents (contract-file spec §2.4). A contract
  whose members were in name order writes the same bytes as before. Two decisions had silently read
  order once it was kept, and now go by name: subsumption's test for two shapes admitting the same
  values, and `janus upgrade`'s sample of an `each-entry` map.
- **S1.21 Form-urlencoded bodies** — **S**, after S1.20. A content component for
  `application/x-www-form-urlencoded`, decoding a body into an ordered document of names and
  values, matched as today's verifier matches a form body; and S1.4's generators applied to it,
  where they warn today.
  *Exit:* S1.1's ledger entries for `compatibility-suite/v1/23-response-with-form-post-body-positive-case`
  gone; corpus cases for a form body, matching and not; and a generator on a form body applied in
  S1.1's harness, with no `generator-failed` warning.
  *Done 2026-10-22* ([ADR 0038](decisions/0038-read-form-bodies-as-a-query-string-through-a-built-in-form-component.md)).
  A built-in `form` content component, `engine/component-form`, decodes a form into the query slot's
  model, an object of string lists in the order names first appear, and encodes one back. Every
  embedding registers it after text, and `engine/hello` lists it. The legacy layer reads a v1–v4
  form body into the same document with `serde_urlencoded`, and the legacy compiler compiles it with
  its query logic, now `compile_parameters`, as today's verifier hands a form to its query matcher.
  So a name the pact lacks is a mismatch in a response too. A form body's request generators go
  through `pact_models`' `FormUrlEncodedHandler`, asking the `pact` generator component. Both ledger
  entries for the compatibility suite's case 23 are gone, and S1.1's harness reads 328 verdicts: 314
  agree and 14 are known. Two corpus cases cover a form body, matching and not, with a rule on a
  name. Not foreseen: today's Rust verifier does not apply generators to a form body.
  `pact_verifier` builds `pact_matching` without its `form_urlencoded` feature, so the handler is
  compiled out, while pact-jvm applies them. Janus applies them (ADR 0038 decision 5), so the new
  `generators/form-body` fixture is a deliberate difference in the ledger, not an agreement. The
  harness's scripted provider gained `form.<name>` patterns to recognise a generated form value.
  Left out: `janus upgrade` still carries a form body across with `body-not-parsed`, which S1.25
  now covers.
- **S1.22 XML bodies** — **L**, after S1.20. An XML content component: elements, attributes, text and
  namespaces, with children in order; the v1–v4 matching-rule paths into XML, attributes and text
  nodes included; and S1.4's generators on XML bodies. This is where the pact-specification cases
  are closed: all 156 that are still skipped are XML.
  *Exit:* every pact-specification case the legacy harness runs passes, with its XML exclusion rule
  deleted and no `janus:skip` left; S1.1's ledger entries for
  `compatibility-suite/v1/19-response-with-xml-body-positive-case` gone.
  *Done 2026-10-22* ([ADR 0039](decisions/0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md)).
  A built-in `xml` content component, `engine/component-xml`, claims the types today's verifier counts
  as XML. Every embedding registers it after JSON and before text, so `text/xml` reaches it, and
  `engine/hello` lists it. It parses with `sxd-document`, as today's verifier does. Its document is
  keyed by element name: the root's local name holds the root, and an element is `#namespace`,
  `@<name>` per attribute, `#text`, and an array of children per local name. So pact's XML paths are
  document paths. The legacy layer reads a pact's XML body into the same document, and a test holds
  that reader to the component's over every XML body in the repository. The legacy compiler walks it
  as `match_xml` does, with three new legacy actions: `legacy:xml-children`, `legacy:xml-only-children`
  and `legacy:parses-as`. Plan paths gained a quoted segment, `['@{urn:names}name']`. Request
  generators on an XML body go through `pact_models`' `XmlHandler`. The legacy harness runs all 741
  cases, with no exclusion rule and no `janus:skip`. Both ledger entries for case 19 are gone, and
  S1.1's harness reads 344 verdicts: 330 agree and 14 are known. Three fixtures are new.
  `bodies/xml-rules`, with mutations, and `generators/xml-body` agree with today's verifier.
  `bodies/xml-unexpected-namespace` is a deliberate difference. Corpus cases `v3-xml-body`,
  `v3-xml-body-mismatch` and `v3-type-rule-on-text` are new. Not foreseen:
  - two of the 156 cases, `unexpected xml namespace` in v3 and v4, fail under today's verifier and
    pact-jvm. pact_matching's own tests ignore them as incorrect behaviour fixed in its V2 engine.
    Janus follows the specification: an element the pact puts in no namespace matches its local name
    in any namespace (ADR 0039 decision 4). Keying children by local name is what makes that free;
  - today's verifier reads every text value against a type rule by parsing it, and Janus compared its
    kind. So an `integer` rule on a query parameter, a header or a path failed where today passes. It
    now reads the text (`legacy:parses-as`), for XML and for every other text slot;
  - `sxd-document` keeps no attribute order, so attributes are in name order;
  - the plan-grammar spec forbids the v1–v4 compiler `expect:absent` and `match:any-of`. The XML walk
    uses neither, but the compiler has emitted `expect:absent` for an empty body since the prototype.
    That reproduces today's verdict on a body the pact declares empty, so the spec now allows it there
    (plan-grammar §4.4, §4.5).

  Left out: `janus upgrade` still carries an XML body across with `body-not-parsed`, which S1.25 now
  covers. A size rule on an element counts its child elements, where today's verifier counts child
  nodes, whitespace included. That difference is deliberate (ADR 0039). A Janus contract's XML text
  is trimmed as a pact's is, CDATA sections included; keeping it as written is S2.10.
- **S1.23 Multipart bodies** — **M**, last of the body kinds. `multipart/form-data` and
  `multipart/mixed`, split at the boundary and each part compared by its own content type through
  the components S1.6, S1.21 and S1.22 add, as today's verifier compares them.
  *Exit:* S1.1's ledger entries for `compatibility-suite/v1/25-response-with-multipart-body-positive-case`
  and its mutation gone; and a v3 pact with XML, form, multipart and binary bodies agrees with
  today's verifier in S1.1, which was S1.6's combined exit.
  *Done 2026-10-22* ([ADR 0040](decisions/0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md)).
  A built-in `multipart` content component, `engine/component-multipart`, claims every `multipart/*`
  type. Every embedding registers it after form, and `engine/hello` lists it. It splits a body with
  `multer`, as today's verifier does. Its document is keyed by part name, with unnamed parts under
  `""`, and a part is `headers`, `filename` and `body`. Each part's body goes through the built-in JSON,
  XML, text and form components the multipart component holds itself; any other part is bytes. The
  legacy layer splits a pact's body the same way and reads each part by its own type, and a test holds
  that reader to the component's over every multipart body in the repository. The legacy compiler
  compares the parts as `match_mime_multipart` does, with one new legacy action, `legacy:mime-part`. A
  reply is decoded under its own label, because its boundary is its own. No body kind is refused any
  more. All four ledger entries for case 25 are gone, and S1.1's harness reads 399 verdicts over 183
  cases: 389 agree and 10 are known. `bodies/multipart-form-data` and `bodies/every-body-kind`, the
  combined exit's v3 pact with an XML, a form, a multipart and a binary body, agree with today's
  verifier, mutations included. Corpus cases `v3-multipart-body` and `v3-multipart-body-mismatch` are
  new. Not foreseen:
  - nothing in the content interface lets one component ask another to decode. The multipart component
    holds the built-in ones itself, which covers everything today's verifier compares a part with; a
    part reaching a declared component is the new S5.6;
  - `multer`'s own `parse_boundary` reads only `multipart/form-data`, so the boundary is read with
    `mime`, as today's verifier reads it. `multer` keeps the last value of a repeated part header, and
    misreads a part with no headers at all by swallowing the next one. Today's verifier shares both;
  - today's verifier checks a rule on the pact's `Content-Type` header against the reply's type in a
    normalised form (`multipart/form-data;boundary=x`, no space) before it compares a body. A regex
    written with the space fails there, and passes in Janus. This holds for any type with parameters,
    not only multipart. It is the new S1.26, and `bodies/content-type-rule-with-a-space` records it;
  - a corpus case tags bytes only at the top of its values, so binary parts are covered by the kernel's
    tests and the verifier fixtures rather than the golden corpus.

  Left out: `janus upgrade` still carries a multipart body across with `body-not-parsed`, which S1.25
  now covers, and request generators on a multipart body are not applied, as today. The differences
  ADR 0040 makes deliberate are where today's behaviour is accidental: a field with a type of its own is
  compared as that type, a part with no `Content-Type` is text, unnamed parts are matched among the
  unnamed ones, and a part that is itself multipart is compared as octets.
- **S1.24 The v3/v4 matching rules the legacy compiler refuses** — **S**. `Values`, `EachKey`,
  `EachValue` and `ArrayContains` compile to a deliberate error node (`legacy/compile.rs`'s module
  docs), so a pact that uses them fails where today's verifier passes it. No pact-specification case
  covers them, which is why the 158 skipped cases never counted them. This was in S1.6's row of the
  findings table, and has nothing to do with body kinds.
  *Exit:* S1.1 fixtures using each of the four rules, matching and not, agree with today's
  verifier; corpus cases for each.
  *Done 2026-10-23* ([ADR 0042](decisions/0042-compile-the-collection-rules-of-a-v1-v4-pact-as-todays-verifier-applies-them.md)).
  The four compile as today's `compare_maps_with_matchingrule` and `compare_lists_with_matchingrule`
  apply them, on a body's objects and arrays. On an object, `values`, `eachValue` and
  `arrayContains` are a `flow:for-each` over its entries that compares each with the pact's value
  for its key, or the pact's first value; `eachKey` holds every key to its rules. On an array,
  `arrayContains` is one `legacy:array-contains` per variant. That action was in the grammar and
  never emitted; it now runs a template and lets one element satisfy two variants, as today, which
  the shape language's `match:contains` does not. S1.1's `matching-rules/` has a fixture per rule,
  with replies that match and that do not, and mutations: 379 verdicts over 183 cases, all agreeing.
  The harness reads 780 verdicts over 367 cases: 768 agree and 12 are known. The corpus cases are
  `legacy/v3-values`, `v4-each-key`, `v4-each-value` and `v4-array-contains`, each with a
  `-mismatch` twin. Not foreseen: an `arrayContains` variant with no `rules` is equality on the whole
  element, an object's extra keys included, and `eachKey` compares only the pact's own members, so a
  `$.prices.*` rule beside it reaches none of the reply's other values. Left out: the four declared
  on text (a path, a header, a query or form value, XML) are still refused, since today reads each
  differently and no fixture shows one; `janus upgrade` still converts them approximately (S1.25);
  and a mismatch inside an entry template is reported at a relative path (`~>.value.id`), as one in
  any rule-driven array already is, for the CLI output review.
  Since 2026-11-23, with S1.1's pin at `pact_verifier_cli` 1.5.0, `eachValue` also applies the rules
  below its values, merging its own into theirs, as that release does after pact-reference#586
  ([ADR 0107](decisions/0107-apply-the-rules-below-an-eachvalue-matcher-as-the-verifier-pinned-at-1-5-0-does.md),
  rholshausen/pact-janus#16); `legacy/v4-each-value-nested-map` and `-list` are its corpus cases.
- **S1.25 `janus upgrade` converts text, binary, form, XML and multipart bodies** — **S**. Split from
  S1.6, which made text and binary bodies verify; S1.21 added form bodies, S1.22 XML ones and S1.23
  multipart ones, which upgrade the same way. `janus upgrade` still carries a body that is not JSON
  across with a `body-not-parsed` finding and asserts nothing about it, so the contract verifies less
  than the pact it came from (plan-grammar spec §4.4's two-path agreement). The contract should declare
  the body's type in `content-types` (contract-file spec §5.5) and shape it: a text body as a string
  with its rules on `$`, a binary one as bytes with a base64 example, a form as an object of string
  lists with its rules on each name, an XML body in ADR 0039's document with its rules on each element,
  attribute and text, and a multipart body in ADR 0040's document with each part's rules on its body.
  A reply of another content type should fail the contract as `legacy:body-type` fails the pact (ADR
  0036 decision 4).
  *Exit:* corpus cases in which a text body, a binary body, a form body, an XML body and a multipart
  body upgrade and reach the pact's verdict (`also-compiled-from`), matching and not; and no upgrade has
  a `body-not-parsed` finding.
  *Done 2026-10-25*, as [ADR 0047](decisions/0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)
  decides it. A text, form, XML or multipart body declares the pact's type, a multipart one without its
  boundary, which the multipart component now reads from a reply's label, and requires the built-in
  component. Octets stay undeclared, as bytes. Each body is shaped over its component's document as the
  legacy compiler compares it, and its evidence is the pact's octets, so a replay sends what the pact's
  verification sends. The reply-type check: the item asked that a mislabelled reply fail the contract as
  `legacy:body-type` fails the pact. It is a pattern on the reply's `content-type` header, for JSON
  bodies too, since a declaration is not a constraint (ADR 0020). The ten `corpora/legacy/upgrade-*-body*`
  cases are the exit, and a test holds every `upgrade-*` case's `also-compiled-from` to what the upgrade
  writes. Not foreseen: a number rule on text had converted to a kind no string has since S1.22, in a
  query, a header or a path too, and now converts to the pattern `legacy:parses-as` reads. `eachValue`
  and `arrayContains` (S1.24) were converted without their own rules. And the shape compiler resolved
  a member whose name has a dot or a brace as another member. `engine/kernel/tests/upgrade_agreement.rs`
  compiles every v1–v4 case in the corpus both ways and finds one verdict, except where a finding says
  why. A header with no rule still converts to `equality`, which is S3.4.

- **S1.26 A rule on the pact's `Content-Type` header, read as today's body check reads it** — **S**,
  a decision first. Found landing S1.23. Today's verifier checks a rule on the pact's `Content-Type`
  header twice: on the header as sent, and again before it compares a body, against the reply's type
  as `pact_models` writes it, with no space before a parameter and the charset in lower case
  (`application/json;charset=utf-8`). A regex written with the space, as most are, passes the first
  check and fails the second, so today fails a reply whose header the rule allows. Janus checks the
  rule once, on the header (ADR 0036 decision 4), and passes it. This applies to any type with
  parameters: a charset, or a multipart boundary. Either the legacy compiler copies the second check,
  or an ADR makes the difference deliberate, since today's own header check passes the same reply.
  *Exit:* the decision recorded, and S1.1's ledger entries for `bodies/content-type-rule-with-a-space`
  gone, or carrying that ADR as their reason.
  *Done 2026-10-23* ([ADR 0043](decisions/0043-check-a-pacts-content-type-once-on-the-header.md)). The
  difference is deliberate: Janus checks a pact's `Content-Type` once, on the header, and does not copy
  today's second check, which pact-jvm does not make either, comparing base types only. Not foreseen:
  the second check is not only the rule's. When the pact's type has parameters, it requires exactly
  those parameters unless the rule matches, so a reply that adds one (`; version=2`) fails it with no
  rule at all, after the header check allowed it. That is the new fixture
  `bodies/content-type-extra-parameter`. The four ledger entries for the two fixtures carry ADR 0043,
  and the harness reads 782 verdicts: 768 agree and 14 are known. A probe of the neighbouring cases
  found no other difference: a charset in another case, a pact type with no parameters, a rule matched
  with the same charset, and a rule written to allow no space all agree. Nothing the engine does
  changed.

- **S1.27 Registry credentials from the resolved configuration** — **S**. Split from S1.9 on
  2026-10-23, for X.3. The WASM loader reads `JANUS_OCI_USERNAME` and `JANUS_OCI_PASSWORD` itself
  (Phase 9 finding 16), so two runs of the same configuration on two machines can differ in whether
  they start, and nothing in the configuration says why: the one place a run still depends on the
  environment of the process that hosts the engine, which lifecycle-hooks spec §7.1 exists to rule
  out. Finding 16's option B: a component declaration's `source` takes an `auth` member,
  `${VAR}`-interpolated by the loader like a hook's `run.headers`, and the redaction rules of §7.3,
  and the frame log's, extended from hooks to component entries. Whether the two variables stay as a
  fallback for `janus component pull`, which has no configuration, is the decision.
  *Exit:* finding 16 closed; a component declaration's registry credential reaches the registry and
  nothing a run reports or logs, with a test, as S1.9's hook secrets have.
  *Done 2026-10-25*, as option B, which
  [ADR 0052](decisions/0052-declare-a-components-registry-credential-in-its-source.md) decides. A
  component's `source` takes `auth`, in the broker descriptor's shape (`basic` or `bearer`), which the
  loader interpolates, and a run's loader presents it and nothing else: a registry that wants a
  credential nobody declared refuses as `unauthorized`, saying where it belongs. The decision the item
  left open: `janus component push` and `pull` keep the two variables, having no configuration and
  not being runs, and the declaration they print names them as its `auth`. Lifecycle-hooks spec §7.3
  names the credential; the frame log, `Debug` and every refusal leave it out, and a malformed one is
  refused without being quoted, which serde's own message would not have done. `cli/tests/cli.rs`
  runs `janus verify` at `trace` against a registry whose token service wants the credential.
  Not foreseen: `--log-level trace` makes loading a component take seconds, since the WASM compiler
  logs at `trace` too; noted for the CLI output review.

- **S1.28 Pending interactions in a contract** — **S**. Split from S1.19 on 2026-10-25, which found
  it through S1.1's upgraded column. A v4 interaction may be `pending`: today's verifier reports its
  failure and does not fail the run, as a pending pact's is reported. `janus verify` does the same for
  a pact (S1.3). A contract has no pending interaction, so `janus upgrade` drops the flag
  (`pending-dropped`), and a failure of the upgraded interaction fails the run. The decision is whether
  pending belongs in the contract at all, beside the broker's pending pacts. If it does, it belongs on
  the interaction, under contract-file spec §3.2's placement rule, since it changes what a verifier
  does.
  *Exit:* `compatibility-suite/v4/01-verifying-a-pending-http-interaction` leaves
  `upgrade-disagreements.json`, or the flag is decided against in an ADR that the entry cites.
  *Done 2026-10-25*, decided against in
  [ADR 0051](decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md),
  which the entry cites. Pending is a fact about two codebases at a moment, which the broker works out
  from the provider's results and a fixed contract version cannot follow, so a contract has no
  pending interactions and a pending contract is the broker's to decide, as a pending pact is.
  The v1–v4 path keeps honouring the flag. `janus upgrade` still converts a pending interaction
  without it (`pending-dropped`), and `--exclude-pending` (`upgrade/pact`'s `exclude-pending`
  option) leaves it out instead (`pending-excluded`), for a pact whose pending interactions are known
  to fail. Not foreseen: a finding after a message or plugin interaction pointed at the wrong
  interaction, because upgrade counted only the HTTP ones; every finding now points at the pact's own
  position.

- **S1.29 The CLI output review** — **S**. The CLI's text grew an item at a time (S1.1–S1.28), and
  the oddities each item met were collected for one pass rather than polished inline. A review of
  every command's output on 2026-10-26, run against the sample provider, corpus fixtures and the
  error paths, found three kinds of thing:
  - *Wrong:* an error's `details` line indented as if it belonged to nothing; `--help` saying
    `--log-level debug` shows the frames, which only `trace` does; `janus upgrade` turning a document
    that is not a pact into an empty contract it calls an exact conversion; `janus explain --variant`
    ignoring an id no pact records, which `verify` refuses (ADR 0041); `explain --index` past the end
    reported as a malformed frame, with a hint to pass `--spec`; `janus publish` saying a broker it
    never reached "did not accept" the contracts; engine errors naming a file by its position
    (`contract 0`) when the CLI knows its path; a `--provider-url` that is not a URL refused by the
    transport, in the transport's terms; `pact_models` warnings at the default log level; and
    `--log-level trace` making a WASM component take seconds to load, since its compiler logs at
    `trace` too.
  - *Noise:* every engine error's `details` printed as raw JSON under its message; error chains that
    carry the HTTP library's layers (`error sending request: client error (Connect): tcp connect
    error: ...`) and the component wrapper's (`component-failed: the 'transport/http' component
    failed: ... [transport-failed]`); a hook that fails an exchange printed twice, the first time
    before the interaction it belongs to, and an aborting hook's error printed twice; `[base]` after
    every interaction of a pact, which has no other variant; summaries that list every zero tally and
    write `interaction(s)`; a run that never started printed as one that "did not complete (0
    interaction(s) in 0 document(s))"; a run stopped at its first failure counting only what it
    reached; and `(os error 2)`-style suffixes.
  - *Help text:* "as today's verifier" for `pact_verifier_cli`, the plan's word and not a user's;
    the global options interleaved with each command's own; and environment variables shown two ways.
  Decided with the review: a run the engine ends before it verifies anything — the broker or a URL
  cannot be fetched, no pacts are selected, a variant is named that nothing records — exits 2, as the
  same refusal for files does, which settles ADR 0041's open consequence. Today's verifier exits 1
  for each of these, and for a pact file it cannot read; `Documentation/verifier-migration.md` says so.
  *Exit:* each finding fixed, with the trycmd and snapbox cases that pin the output changed to match.
  *Done 2026-10-26*, in three commits, one per kind. Two findings moved to S1.30, since the engine
  writes the text and the corpora pin it: "Expected a integer", and the `pair(s)` and `variant(s)`
  in `janus check`'s report. Not foreseen:
  - `verify` and `upgrade` called a source they could not read "the session's interactions cannot
    produce a valid contract", `consumer-session/finalise`'s message. Reading a document now has its
    own.
  - The hook host's body excerpt always dropped the last character.
  - A stopped run's summary could not say how much it left: the count was only ever the hook
    report's, which a run with no hooks does not have. The summary now has `variants.not-run`
    (protocol spec §9.6).
  - Several messages leaned on their `details`. `variant-not-found` now names the recorded ids, and
    `hook-http-failed` quotes the reply's body.
  - The registry's credentials hint said "declare them" with nothing for "them" to name.
  - `broker-unreachable` said "the Pact Broker" of a pact fetched by its URL.
  Errors that name a file by its position are mapped back to the file by the CLI, which alone knows
  it. The URL flags are checked as the command line is read. The help names `pact_verifier_cli`, puts
  `--log-level` and `--no-colour` under "Global options", and shows every variable as
  `[env: NAME]`, never its value.

- **S1.30 Mismatch paths and absent values in plan text** — **S**, split from S1.29 because each
  changes what the engine reports, and so the specifications and corpora. A mismatch inside a
  `flow:for-each` template is reported at a relative path (`~>.value`, `~>`) without saying which key
  or index, as every rule-driven array has been since the prototype and ADR 0042's entry templates
  are; a mismatch from an action whose first child is not a `resolve` has no path at all
  (`expect:size(legacy:xml-children(...))`); an absent value prints as `NULL` in executed plan text,
  indistinguishable from a null; and a container for a member with no name is labelled `"$."` or
  `"$.[0]"` (a multipart body's unnamed parts). Also the article in kind messages ("Expected a
  integer", "a array"), and the plurals in `subsumption/decide`'s report text, which `janus check`
  prints (`0 pair(s) blocked`, `2 of 2 variant(s)`) and the corpora pin.
  *Exit:* every mismatch the corpora record has an absolute path; plan-grammar spec §3 says how an
  absent value prints, and the corpus snapshots follow it.
  *Done 2026-10-26.*
  - **Paths:** the interpreter carries, beside each current item, where it is in the interaction. A
    `resolve-current` records the absolute path it resolved, and a mismatch is located there.
  - **Path for a computed value:** a mismatch whose value under test is computed takes the path of the
    computation's own first child. The new corpus case `v3-xml-min-children-mismatch` is the first to
    record such a path.
  - **Spec:** plan-grammar spec §2.3 states both rules. §3.2 writes an absent value as `ABSENT`.
  - **Labels:** they are built from a second path, quoted as resolves are. The dimension path the
    labels used is also what variant ids are made of, and those are recorded, so it is unchanged.
  - **Corpus:** four `case.json` files lost a relative path, and five gained "an integer" or "2 items".
  Not foreseen:
  - The new case is one the upgrade does not agree with: a size rule on an XML element counts its
    children of every name, which no shape counts. The upgrade says so (`rule-unmapped`), so the case
    joins the agreement test's known list.
  - A label at a slot's root was never shortened (`:"$.response.body[0]"`). It is now `:"$[0]"`.
  - `janus upgrade`'s own findings still say `position(s)` and `rule(s)`; nothing here changed them.

- **S1.31 Colour in the CLI's output** — **S**, the first of the user-experience work that follows
  S1.29's review. Only the plans `explain` and `--explain-failures` print were coloured (plan-grammar
  spec §3.3). Every other line was plain on a terminal too, so a run's one red `FAILED` among forty
  `ok`s, or `check`'s `BLOCK`, had to be read for.
  *Exit:* every command's text output is coloured on a terminal and byte-for-byte unchanged off one,
  under `NO_COLOR` and under `--no-colour`, with tests that hold both.
  *Done 2026-10-26.*
  - **One palette** (`cli/src/style.rs`): green for a pass, red for a failure, yellow for what is
    worth a look but did not fail, blue for a location, dim for the line that explains the one above.
    Blue is the colour plans give a `resolve`, so a mismatch's path matches the plan beside it.
  - **Stripped in one place.** Every line `janus` prints goes through `anstream`'s auto stream, which
    drops the colour off a terminal. No caller chooses a styled or a plain way to print. Contract
    bytes and completion scripts are written as they are.
  - **`verify`, `publish`, `upgrade` and `component`** colour their status tags, the summary's status
    and its non-zero tallies, mismatch paths, and `upgrade`'s finding groups, by kind.
  - **`check`** colours the page `subsumption/decide` writes by its markers (`✗ ✓ ? ! ~ -`,
    `=> BLOCK|WARN|PASS`). The subsumption-check spec §6.4–6.5 and engine-protocol spec §8.6 fix
    those markers, so the CLI reads a specified grammar, not prose.
  - **Errors and help.** A command's `janus <command>:` error line is red, as clap's `error:` is.
    `--help` uses cargo's colours.
  Not foreseen:
  - `--no-colour` never reached `--help` or usage errors, since clap prints them while it parses and
    the flag was read afterwards. It is now read from the command line first.
  - clap ends a wrapped line with a space when the wrap falls inside a styled `[env: …]` note, even
    with the colour stripped. Those notes stay plain.

- **S1.32 `explain` chooses an interaction by its description** — **S**. `janus explain` took the
  interaction only by its position, `--index`. Nobody reading a pact knows where in it an interaction
  sits, so finding one meant counting, or running the command again with the next index until the
  right description came up.
  *Exit:* `--description <TEXT>` chooses the interaction, and a description that names none, or
  several, lists what there is to choose from.
  *Done 2026-10-26.*
  - **Matching:** an exact description wins. Failing one, it is the one whose description contains
    the text, ignoring case. An exact match taking precedence is what lets a description that is the
    start of another's be chosen at all (`a request for an order` beside
    `a request for an order that does not exist`).
  - **Several or none:** either is a usage error, exit 2, listing the candidates by position with
    their provider states. A pact describes interactions alike when only their states differ, and
    the states are what tells them apart; the position is what `--index` takes.
  - **In the CLI, not the protocol.** `verification/explain` takes an `index`, and the CLI turns the
    description into one, as it already checks `--index` against the document before the engine
    is asked. Which interaction of a file was meant is the command line's question. `--description`
    cannot be combined with `--index` or `--spec`.

- **S1.33 Errors carry their causes as a chain** — **S**. Decided by
  [ADR 0054](decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md),
  decisions 1–3. An error's causes are flattened into its `message` where it is produced, so a host
  cannot tell the headline from the root cause. The CLI guesses at the layers: `render_error`
  leads a `component-failed` error with the component's own code.
  - An `EngineError`, and a component's error document, may carry `chain`: its layers outermost
    first, each in its own words.
  - `message` stays the complete sentence.
  - `engine/http-client`, the broker client and the hook host produce chains instead of joined
    strings.
  - The CLI leads with the innermost coded layer and the root cause, and `--error-chain` prints
    every layer.
  - **How it is built:** with the standard library and a small type the kernel owns, not anyhow.
    - A `Layer` is `{ code, message }`, the shape that crosses the wire.
    - A helper walks a foreign error's `source()` chain (reqwest, io, serde) into layers. It takes
      the producer's rule for which layers are only wrappers, so `describe`'s filter moves into it.
    - A `Context` trait on `Result` adds an outer layer, with `.context(message)` or
      `.layer(code, message)`. It reads like anyhow's at a call site, but a layer can carry a code
      and the result is still a plain value.
    - Where a host crate's errors are typed, thiserror's `#[source]` keeps the cause as an error
      rather than a string: `LoadError::Unreadable` keeps its `io::Error`. thiserror is already in the
      tree.

  *Exit:* the engine-protocol and component-interfaces specs and their schemas carry `chain`. The
  bindings are regenerated, and every error the HTTP client, broker client and hooks produce
  carries one. `render_error` has no case for a code. The trycmd and snapbox cases show both
  renderings.
  *Done 2026-10-26.*
  - **Kernel:** `engine/kernel/src/chain.rs` has `Layer`, `layers_of` over a `source()` chain, and
    `Context`. `EngineError` and `ComponentError` carry `chain`, and `component_failed` writes its own
    layer, then the component's.
  - **Producers:** the HTTP transport, the broker client's unreachable, refused and not-JSON answers,
    and the hook host's `http` and `exec` failures carry chains. An error with no cause carries none,
    as the spec allows.
  - **CLI:** an error leads with its innermost coded layer, and says its root cause on a
    `caused by:` line beneath. `--error-chain` prints every layer.
  - **Specs:** engine-protocol §10.1, component-interfaces §11.1 and §11.3, the lifecycle-hooks spec,
    and both error schemas. The bindings gain `ErrorLayer`.
  Not foreseen:
  - **`SendError` says only its own layer**, as Rust's errors conventionally do, with its causes as
    `source()`. Every caller that printed it now reads the chain or joins it.
  - **A failing `exec` hook says why.** Its stderr was only in `details`, which text never shows. Its
    last stderr line is now the root cause, as an `http` hook's reply body already was.
  - **Wording changes.** A broker's retry-after note moved onto the answer it describes, ahead of the
    broker's explanation. A configuration that cannot be read no longer says `(os error 2)`.
  - **`Context` has no caller yet.** None of this item's producers adds a layer above an error it
    already has, so `.context()` and `.layer()` are tested but unused until one does.
  - **Out of scope:** the HTTP client's configuration errors stay a position and a sentence. They are
    problems with what was asked for, not chains of causes. The WASM loader's and OCI registry's
    errors carry no chain yet.

- **S1.34 Display text is marked with segments** — **M**, after S1.33. Decided by
  [ADR 0054](decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md),
  decisions 4–8. A host styles the engine's text by recovering structure the engine had. The CLI
  re-tokenizes plans by linking the kernel, which no SDK can do, and parses the `check` page's
  markers.
  - A host that declares the `segments` capability receives `text-segments` and
    `message-segments` beside the strings: pieces whose texts, joined, are the string, each with a
    `kind` from one open vocabulary.
  - The first carriers are the plan text forms, the `subsumption/check` and `subsumption/decide`
    text, and mismatch messages.

  *Exit:*
  - The engine-protocol spec defines the capability, the sibling rule and the kinds, and
    plan-grammar spec §3.3 says segments are how a host styles a plan.
  - The kernel's renderers write through one builder that produces both, and a corpus test holds
    every recorded text form to its segments.
  - `cli/src/highlight.rs` maps kinds to styles, with no tokenizer call or marker parser.

  *Done 2026-10-26.*
  - **Kernel:** `engine/kernel/src/display.rs` has the builder, `Marked`, which keeps text and
    segments together. The plan renderer, the subsumption block and the `can-i-deploy` page write
    through it. The interpreter marks the values a mismatch's message quotes. Every message is
    unchanged, and the corpora pin them.
  - **The check:** the corpus runner holds each case's renderer segments to the tokenizer's reading
    of its text, piece by piece. The tokenizer is now a test of the renderer.
  - **Protocol:** the `segments` capability, `text-segments` and `message-segments`
    (engine-protocol spec §2.7, `display.schema.json`). The carriers are explain's two text forms,
    the `executed-plan` event, decide's page, and the mismatches of explain and of
    `interaction-result` events. The bindings gain `Segment` and a typed `Mismatch`.
  - **CLI:** it declares the capability, and colours plans, the `check` page and mismatch values
    from segments. It no longer calls the kernel to style.
  Not foreseen:
  - **`subsumption/check` has no text.** Only `decide` sends a page, so the ADR's
    `subsumption/check` carrier has nothing to carry.
  - **`--output json` would have carried segments**, since the run summary's failures include
    mismatches. A command asks for segments only when it prints text.
  - **The generator mishandles a `$ref` with a sibling `description`.** It names one copy
    `Segments1` and never declares it. The carriers reference `Segments` bare, and the description
    lives on the definition.
  - **A consumer exchange's mismatches stay plain.** They reach SDKs, which style nothing yet. They
    gain segments under the same rules when an SDK needs them.
  - **A mismatch log line printed the marks.** It `Debug`-printed whole mismatches, so it now prints
    only path and message.
- **S1.35 The v4 `statusCode` matcher** — **S**, found by S1.15's examples. pact-js's `matchers`
  example checks a response's status by class (`success`). The legacy compiler refuses the rule, so
  `janus verify` fails an interaction today's verifier passes, and `janus upgrade` writes it as
  `http:status-class`, an operator no component contributes yet. The built-in HTTP component
  contributes the operator, and the legacy compiler uses it for a pact's rule, so the kernel still
  knows nothing of HTTP statuses.
  *Exit:* `examples/pact-js/matchers` has no entry in `corpora/verifier/disagreements.json`, and an
  upgraded contract with a status class verifies.
  *Done 2026-10-30* ([ADR 0057](decisions/0057-the-http-component-runs-http-status-class-as-an-in-tree-matcher.md)):
  - `engine/component-http` implements the matcher interface's `apply` for `http:status-class`: a
    `class` (`success`, `client-error`, …, the ranges today's verifier checks) or a list of `codes`.
  - An embedding registers a matcher compiled into it with `Engine::register_matcher`, and every scope
    runs its actions through `matcher/apply` as it runs a declared component's. `janus` and
    `janus-engine` register the HTTP one; the WASM engine, which has no HTTP component, fails the node
    by name.
  - The legacy compiler compiles a pact's `statusCode` rule to the same action, with the members
    `janus upgrade` writes. The upgrade now writes a code list as `codes`.
  - Evidence: `corpora/verifier/matching-rules/status-code`, every class and a code list, with
    mutations past each class's edge, where both verifiers and the upgraded contracts agree on all
    46 verdicts; `corpora/legacy/v4-status-class` and its `-mismatch` twin, compiled from the pact and
    from its upgraded contract. pact-js's `matchers` example verifies in full, and its upgraded
    contract's interaction joins the other three in the upgrade ledger, on S3.4's charset difference.

**Stage 1a is done when** S1.1 reports zero unexplained disagreements over the fixture corpus, the
pact-specification cases pass in full, and pilot providers have run `janus verify` beside their current
verifier on real pacts, from a broker, with identical results for a release cycle.

#### Stage 1b: provider-side integrations for the ecosystems that verify inside a test

Most providers do not run a CLI. They run verification inside a test: pact-jvm's provider runner with
state methods, pact-js's `Verifier` with state handlers, and the same in Go, .NET and Python. The
hook that makes an in-process state handler possible already exists on paper: the test process serves
a loopback endpoint and the configuration names it as an `http` hook (lifecycle-hooks spec §8.4). No
SDK implements it, and the SDK specification covers only the consumer side.

- **S1.14 The provider side of the SDK specification** — **M**. A provider section of
  `behavioural-spec.json` and conformance cases for it: verify-in-test, state handlers and request
  filters as loopback hooks, selecting pacts by selector, publishing results, and the per-variant
  result surface, including a filter naming no recorded variant and a filtered run (S1.17, whose
  cases are protocol-level tests until then). The thinness layers for it in each SDK's `thinness.json`.
  *Exit:* the conformance lint passes with provider ids; both drivers run the provider cases.
  *Done 2026-10-30*, as [ADR 0055](decisions/0055-verify-a-provider-in-a-test-through-the-run-with-handlers-as-loopback-hooks.md)
  decides. The behavioural specification has a `verification` category: `verifier`, `state-handler`,
  `request-filter` and `verify`, with 23 conformance ids. The conformance suite has a `provider`
  category, 14 cases against the scripted engine, which now calls the SDK's hooks during the run as a
  real engine would, and one `live` case, in which the real engine calls a test's state handler and
  request filter against a provider the driver serves. Both SDKs pass all 62 cases. Each has a
  provider API of its own: `Verifier` in TypeScript, `Verifier.forProvider` on the JVM. A verify is
  one run, with the handlers served on a loopback endpoint behind a bearer token for that run. Not
  foreseen: an SDK had no way to read `verifier.janus.yaml` without writing a loader of its own, so
  the engine's host loads it (`config/load`, engine-protocol spec §8.8, behind `config-loading`).
  The thinness audit has a `loopback` layer, and the TypeScript idiomatic budget moved from 700 to
  850 for the four primitives. A result's interaction is the engine's reference to it, an object,
  not its description, and the spec's own example had it as a string. The JVM SDK resolved a
  relative path without normalising it, which the `config-loaded` case found. Left for S1.15:
  message producers (pact-js's `messageProviders`, a `produce-message` hook whose answer is a whole
  `parts` document), and every test-framework integration.
- **S1.15 JVM and JavaScript provider integrations** — **L**. A JUnit 5 provider runner and a
  `Verifier`-shaped API for Jest and Vitest, over the subprocess, from generated bindings, under the
  thinness audit. Each ships with a migration note from today's annotations and options.
  *Exit:* pact-jvm's and pact-js's provider example suites run on the new integrations with
  identical results in S1.1.
  *Done 2026-10-30*, as [ADR 0056](decisions/0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md)
  decides. The behavioural specification gains `message-producer`: a test's message producers are
  loopback `produce-message` hooks, as S1.14's handlers are, and a verifier takes the HTTP
  transport's other options as `transport`. Both SDKs pass all 66 conformance cases, including a
  live one in which the real engine asks a test's producers for two messages.
  - The JVM SDK has `JanusProviderExtension`, with `@State` and `@ProvidesMessage` methods. A
    `@TestFactory` returns one dynamic test per interaction result, as the one run reports it
    (`Verifier.start()`).
  - The TypeScript SDK has `pact-janus/verifier`: pact-js's `Verifier`, `MessageProviderPact` and
    `providerWithMetadata`, mapping each option as S1.13 maps the CLI's. It is the thinness audit's
    new `facade` layer.
  - [`provider-test-migration.md`](provider-test-migration.md) is the migration note for both.
  - pact-js's seven runnable provider examples are ported to `sdks/typescript/test/examples`;
    `plugins` is left out, since ADR 0045 refuses a pact plugin. Seven of pact-jvm's JUnit 5 provider
    tests are ported to `PactJvmExamplesTest`. Their pacts are S1.1 fixtures
    (`corpora/verifier/examples/`, and S1.7's `messages/` ones), and every interaction reaches the
    verdict S1.1 records there.
  - Not foreseen:
    - An in-test producer has no reply to take a `contentType` from, and every pact-jvm message pact
      expects one in its metadata. The engine now reads a missing one as the message's own type.
    - pact-js's `matchers` example uses the v4 `statusCode` matcher, which the legacy compiler
      refuses. It is ledgered against the new S1.35.
    - pact-jvm passes `ProviderStateInjectedTest` by generating the expected `LOCATION` header from
      provider-state values, which today's `pact_verifier_cli` does not do. Janus agrees with today's,
      so that fixture records no `expected`.
    - Express adds `charset=utf-8` to every JSON reply, which an upgraded contract's `Content-Type`
      equality fails. These are ten more S3.4 entries in the upgrade ledger.
  - Budgets: the JVM idiomatic layer moved from 2,000 to 2,100 lines and its integration layer from
    140 to 280. The TypeScript facade's is 300.
- **S1.36 Releases of the SDKs** — **M**. Stage 1b's exit needs pilot providers verifying from
  their own test suites, and neither SDK is released: each is at `0.0.0`, a pilot builds it from a
  checkout, and an installed one finds no engine unless it is named or on the `PATH`. The pinned
  resolver S0.10 wrote is test code. Decided by
  [ADR 0060](decisions/0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md):
  each SDK is a knope package of its own, released as files on a GitHub release tagged
  `<package>/v<version>` (an `npm pack` tarball; jars, POMs and Ivy descriptors), and fetches the
  engine its pin names on first use. Registries wait for graduation (S2.9), or for a pilot who
  cannot use a release this way.
  *Exit:* `typescript-sdk/v0.1.0` and `jvm-sdk/v0.1.0` are released. A project outside the repository
  installs each from its release with no Rust toolchain and no `JANUS_ENGINE`, and runs a consumer and
  a provider test against the engine the SDK fetched.
  *Built 2026-10-31*; the exit waits on the first release of each:
  - `knope.toml` has three packages, `engine`, `typescript-sdk` and `jvm-sdk`. The `Change file`
    workflow asks for a change file naming each package a pull request ships in, and
    `prepare-release.yml` takes `<package>=<version>` overrides.
  - `release-sdks.yml` releases an SDK whose version has no tag. It runs the suite against the pinned
    engine with no Rust, then installs the packed files into `sdks/<sdk>/release-check`, copied out of
    the repository, on Linux (x86_64 and aarch64), macOS and Windows. It tags and publishes only then,
    and installs the published release by its URL.
  - The TypeScript SDK's pin is `src/engine/pin.ts`, which `engine-pin` writes beside
    `sdks/engine-release.json`, since its CommonJS build cannot find a JSON file shipped beside it. The
    JVM SDK's build copies the JSON into its jar. `release.yml`'s `engine-pin` branch now carries both,
    and a change file for each SDK.
  - The resolvers moved from each SDK's tests into its `embedding` layer. Its budget went from 250 to
    370 lines in TypeScript, and from 300 to 480 in the JVM SDK.

  *Done 2026-10-31*: `typescript-sdk/v0.1.0` and `jvm-sdk/v0.1.0` were released that day, and
  `v0.1.1` of each after them, pinning engine 0.4.3 for S1.37. Each release's `release-check`
  installed the packed files outside the repository on every operating system, with no Rust toolchain
  and no `JANUS_ENGINE`, and ran a consumer and a provider test against the engine the SDK fetched.
- **S1.37 The engine's logs, where each runtime's are** — **S**, found verifying PactFlow's
  `example-provider-springboot` through the JVM SDK. Both SDKs inherit the engine's stderr, and only
  `RUST_LOG` sets how much it logs. On the JVM the logs reach no logging framework, no test report
  and no IDE, and Spring's `logging.level` cannot reach them. The pact-js facade ignores `logLevel`.
  Decided by
  [ADR 0061](decisions/0061-the-engines-logs-are-the-runtimes-own-set-and-shown-by-its-logging-configuration.md).
  *Done 2026-10-31*:
  - `janus-engine` and `janus` write each event as a JSON line with `JANUS_LOG_FORMAT=json`.
  - The JVM SDK logs the engine's events through SLF4J, to `io.pact.janus.engine`, whose level
    becomes `RUST_LOG`. `example-provider-springboot` shows them, in Spring's log format and in its
    test report, from `logging.level.io.pact.janus.engine=DEBUG` in `application.properties`.
  - The TypeScript SDK takes `logLevel` on `Janus` and `Verifier`, which the facade passes through,
    else `LOG_LEVEL`, else `warn`.
  - A `RUST_LOG` that is set is passed as it is, in both SDKs.
  - Budgets: the embedding layer moved from 480 to 600 code lines in the JVM SDK, and from 370 to 390
    in TypeScript.
  - Not foreseen: its first `Release SDKs` rehearsal ran the JVM SDK against the pinned 0.4.2, which
    predates `JANUS_LOG_FORMAT`, and failed, as it should, since an SDK release pinning 0.4.2 would
    ship this broken. Two things changed with it. The JVM SDK writes a line that is not an event to
    the test's stderr as it is, so an older engine's text is not logged at a level it never had. And
    an SDK whose release comes with an engine release waits for the pin, each SDK released on its own
    (ADR 0060 decision 7, amended).
- **S1.38 A v1–v4 number's kind is how it is written** — **S**, found by S2.5b's `OkHttpTest`. Today's
  verifiers and mocks call `100.0` a decimal and not an integer, by its JSON text. The engine calls it
  an integer, since `1` and `1.0` are one value in the shape language (shape spec §4.2). So a provider
  that answers `100.0` to a pact's `decimal` rule fails `janus verify` and passes today, and the facade's
  mock refuses what pact-jvm's accepts. The legacy compiler compiles a v1–v4 `integer` and `decimal`
  rule to a check on the number as written, which the document model keeps; the shape language's own
  `integer` and `decimal` keep their meaning. An ADR decides it, with corpus cases on both sides.
  *Exit:* S1.1's harness has a fixture whose provider answers `100.0` and `100` to `decimal` and
  `integer` rules, with no entry for it; `OkHttpTest` runs on the facade.
  *Done 2026-11-05*, as [ADR 0072](decisions/0072-read-a-numbers-kind-from-how-it-is-written.md)
  decides, and not as this item proposed: a check in the legacy compiler alone cannot reach an
  upgraded contract or the facade's mock, which compile from shapes.
  - A number is an integer when written with no fraction or exponent and in 64 bits, and a decimal
    otherwise: contract-file spec §2.4's classification, and serde_json's, which today's verifier
    reads. One function decides it (`plan::is_written_integer`), and `match:integer`,
    `match:decimal`, subsumption's value membership and the provider-shape recorder ask it. The shape
    spec's `decimal` already read the written form (§4.2); `integer` now does too, and equality is
    unchanged. The legacy compiler is unchanged.
  - `corpora/shapes/number-kinds-as-written/` and `corpora/legacy/upgrade-number-kinds/`, each with a
    `-mismatch` twin, pin it in a shape and in a pact and its upgraded contract.
  - S1.1's `matching-rules/number-kinds` fixture answers `decimal`, `integer` and `number` rules with
    `100.0`, `100`, `100.00` and `1e2`, with mutations, and has no entry in either ledger. Before the
    change it had three disagreements.
  - `OkHttpTest` runs on the facade, and its contract matches `janus upgrade` of pact-jvm's pact.
- **S1.39 A map's `eachKey` and `eachValue` together** — **S**, found by S6.1a6a's `object_matching!`
  case. A v1–v4 map may carry both rules on one path, as pact_consumer's `object_matching!` writes them
  with `each_key` and `each_value`. `janus upgrade` converted only the first map-entry rule in the list
  and discarded the rest: with `eachKey` first, the `eachValue` rule went under `eachKey`'s own `lossy`
  finding, which did not say so, and with `eachValue` first the `eachKey` rule went with no finding, so
  the contract admitted any key and nothing reported it.
  *Exit:* corpus cases with both rules in either order, an S1.1 fixture with no entry, and
  `consumer-test-migration.md`'s `object_matching!` `each_key` row re-read against the conversion. Done:
  - Every rule on the map is converted (`entries_shape` in `engine/kernel/src/legacy/upgrade.rs`):
    `eachKey` to `each-entry`'s keys, `eachValue` or `values` to its values, and a size rule or `notEmpty`
    beside them to its `min` and `max`. One it has no place for is a `lossy` finding naming it. `eachKey`'s
    own finding is left where no `eachValue` or `values` rule holds the values. The conversion is
    one-for-one, so it has no ADR.
  - The legacy compiler already applied every rule, though this item first said it did not (ADR 0042).
    `matching-rules/each-key-and-value`, 16 interactions and the mutations of their replies, agrees with
    today's verifier, compiled directly and upgraded; before, 45 of the contract's verdicts did not.
  - Not foreseen: a map the pact gives no members has its values left open, since today's verifier has
    nothing to compare them with, and an `arrayContains` on a map converts as the `values` rule it is.
    An `OR` of rules at the values' own path, beside both entry rules, holds only the pact's own members
    today, and is reported as lost.
  - Left out: a list's `eachValue` beside another rule, which is S1.40.
- **S1.40 A list's `eachValue` beside another rule** — **S**, found by S1.39. `janus upgrade` converted an
  `eachValue` rule on a list only when it was the list's first rule, and then only that one. With
  `eachValue` before `min: 2`, the bound was dropped with no finding, so the contract admitted a list of
  one that the pact fails. With `min: 2` first, the `eachValue` rule was dropped, and the finding was about
  an element's rules rather than the list's.
  *Exit:* an S1.1 fixture with the rules in either order and no entry in either ledger, and a finding
  that names whatever an `OR` leaves out. Done:
  - The elements come from `eachValue` and the bounds from every size rule beside it, in any order
    (`entry_ruled_array` in `engine/kernel/src/legacy/upgrade.rs`). `matching-rules/each-value-and-size`, 12
    interactions and the mutations of their replies, agrees with today's verifier compiled directly and
    upgraded; before, 24 of the contract's verdicts did not.
  - Of an `OR`, the first rule survives and the finding names the others. `arrayContains` beside another
    rule converts wherever it is written, and the other is named.
  - Not foreseen: a `min` or `type` rule beside `eachValue` also holds each element to its example's kind,
    which matters where `eachValue`'s own rule does not say one: a `regex` admits the number `1` for the
    text `"1"`. One shape cannot say both, so it is reported. A map's own members are held the same way,
    and S1.39's conversion now reports it too.
  - Not foreseen: `notEmpty` on a list, with nothing beside it, gave no bound, so the contract admitted
    `[]`. It is now `min: 1`, and several size rules on one list are all kept.
- **S1.41 A list with a rule, compared as today compares it** — **S**, found by S1.40. The legacy compiler
  compared every element of a reply's list with the pact's first element when the list has a rule. Today's
  verifier compares the element at each index with the pact's element there, and only those past the pact's
  end with its first (`match_list_contents`), and it checks nothing at all, a size included, when the pact's
  list is empty (`compare_lists_with_matchingrule`). So `janus verify` failed replies that pass today:
  - `["red", "blue"]` with an `equality` rule, answered with the same list;
  - `["red", 1]` with a `type` rule, answered `["blue", 2]`;
  - `[]` with a `min: 2` rule, answered `["blue"]`.
  *Exit:* an S1.1 fixture of the three cases and their neighbours, with no entry in the ledger of
  disagreements with today's verifier, and any in the upgrade's naming the ADR. Done
  ([ADR 0135](decisions/0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md)):
  - `compile_elements` in `engine/kernel/src/legacy/compile.rs` compiles each position from the pact's
    element there, under the rules for its index. Positions that all make one check are still one
    `flow:for-each`; others are the new `legacy:for-each-by-index`. No plan in the corpus changed.
  - `janus upgrade` converts a list whose elements differ to an `array`, one entry a position, reported as
    `rule-narrowed`, since it holds one length where the pact admits any; and an `equality` rule on a list to
    the whole list's `equality`.
  - `matching-rules/list-elements-alike` and `list-elements-mixed`, 46 interactions and the mutations of their
    replies, agree with today's verifier on every verdict; before, 244 of 992 did not. The upgrade's ledger
    has 47 entries, all lists of another length than a mixed list's own, which the contract fails.
  - Not foreseen: a `regex`, `include`, `number`, `date` or similar rule on a list failed every reply, since
    the compiler applied it to the list itself, where today's verifier applies it to the elements only. And a
    `notEmpty` rule on a list passed a reply that was a text.
  - `facade/pact-jvm-matchers-collections` left each `eachArrayLike` open, so its four lists were nested in
    one another, and its pinned contract had only the first, with the second's bound. The test now closes
    each, and the contract has all four with their own bounds.
- **S1.42 An unlabelled reply, and an empty one under a type rule** — **S**, found by S6.13. Two cases where
  `janus verify` passes what today's verifier fails, whatever the body's type:
  - a reply with no `Content-Type`, to a pact that names its body's type and no header. Today's verifier
    detects a type from the reply's octets and compares that (`Expected a body of 'text/csv' but the actual
    content type was 'text/plain'`); the legacy compiler's `legacy:body-type` admits a reply with none. The
    upgraded contract's `optional` header does the same.
  - an empty reply to a text or binary body with a `type` rule. Today's verifier compares whether there is a
    body first (`Expected body Present(44 bytes, text/plain) but was empty`); the rule alone admits `""`.
  *Exit:* the S1.42 entries for `bodies/yaml` leave the ledger, and fixtures for `text/csv`, `text/plain` and
  `application/octet-stream` agree. Done
  ([ADR 0137](decisions/0137-hold-an-unlabelled-reply-to-its-detected-type-and-a-ruled-body-to-having-content.md)):
  - `bodies/unlabelled-reply` and `bodies/empty-reply`, 42 interactions and the mutations of their replies,
    agree with today's verifier on every verdict, and the 11 entries for `bodies/yaml` are gone.
  - `legacy:body-type` reads the type the reply's octets are detected as, by today's own function, when no
    label gives one. A rule on a whole text or binary body is applied only when it has content.
  - `janus upgrade` requires the `Content-Type` when the pact's own body would not be detected as its type,
    and writes a `type` rule on a whole text or binary body as `not-empty`. The upgrade's ledger has 7
    entries, each reported by a finding.
  - Not foreseen: the check failed replies today passes, `application/xml` for a `text/xml` body and a type
    that differs in its `+suffix` alone. Both now pass, here and in the contract's pattern.
  - `messages/text-contents` found S1.43.
- **S1.43 A v4 message's type is not held to as metadata** — **S**, found by S1.42. Today's verifier reads a v4
  asynchronous message as a v3 one, which copies the type its contents name into its metadata as `contentType`
  when the metadata has none (`AsynchronousMessage::as_message`), and then compares the metadata. So a
  message produced with no `Content-Type` fails there (`Expected metadata key 'contentType' to have value
  '"text/plain"' but was '""'`), and `janus verify` passes it when its contents are detected as the pact's
  type. The upgraded contract fails it. It must not fail a producer in a test that gives no type (ADR 0056
  decision 1). *Exit:* the S1.43 entries leave both ledgers. Done
  ([ADR 0138](decisions/0138-hold-a-message-to-its-contents-type-as-metadata-when-it-states-one.md)):
  - `messages/contents-type-as-metadata`, 19 messages, agrees with today's verifier on every verdict, and
    the S1.43 entries are gone from both ledgers.
  - Wider than the item said: every unlabelled v4 asynchronous message passed, JSON included, and so did a
    type spelled otherwise (`application/xml` for `text/xml`).
  - The type is compared only when the message states one, `$.message.stated-type`, so a producer in a test
    that gives none is held to its contents alone.
  - Not foreseen: the contract of a synchronous or v3 text message failed an unlabelled reply its pact
    passes. Its pattern now admits an empty type.
  - A contract still reads an unlabelled message by its contents (ADR 0067), so it passes some its pact
    fails: 8 entries in the upgrade's ledger, each reported by a finding.
- **S1.44 An upgrade finding's `target` names the interaction it is about** — **S**, found by S1.43.
  `janus upgrade` writes a contract's interactions in identity order (S2.11), after its findings have taken
  their `target` pointers in the pact's order. So a finding about a pact whose interactions are not already in
  that order points at another interaction of the contract; its `path`, into the pact, is right. *Exit:* each
  finding's `target` resolves to what it describes, for a pact in any order. Done: each target is pointed at
  its interaction's place once the contract is sorted. Two more cases had the same fault: a v3 message pact's
  targets were under `/messages`, which a contract has not got, and an interaction left out moved every one
  after it.
- **S1.45 An SDK fails when the engine cannot read its frame** — **S**, found by S6.1b2. The engine reads JSON
  to 128 levels, and answers a frame nested deeper with a `malformed-frame` error whose id is empty, since it
  never read one (engine-protocol spec §4.4). The TypeScript SDK matches answers by id and waits for ever, so
  a body about 60 objects deep hangs its test and says nothing. The Rust SDK's pipe is
  written the same way. The JVM SDK's takes an answer with no id as the outstanding request's, there being
  one at a time, and so does Ruby's. *Exit:* in every SDK, a test of a body too deep for the engine fails with the
  engine's error, as Ruby's has. Done 2026-12-23:
  - An error with an empty id is the answer to every request outstanding, which engine-protocol spec §4.4 now
    says. The conformance case `live/document-too-deep-to-read` holds each SDK to it.
  - The engine answers a frame that is only too deep under its own id, which it can read without its body.
  - Not foreseen: the JVM SDK did not hang, but failed with its pipe's exception, not the engine's error.
- **S1.46 `janus upgrade` converts a pact whose interaction has an empty description** — **S**, found by
  S6.1b6c. Today's libraries let a test give none, and the pact gem's own gRPC test records `""`.
  `janus verify` verifies such a pact, as today's verifier does, but a contract's description cannot be empty,
  so `janus upgrade` refuses the whole pact as `contract-invalid`. *Exit:* the pact upgrades, the interaction
  with a description the upgrade makes and reports as a finding, and two such interactions with the same states
  do not collide. Done 2026-12-23:
  - It is described by what it is (`GET /orders/1`, `a grpc message`), reported as `description-made`, and never by
    its place in the pact, so the same interaction upgrades to the same description each time.
  - An upgraded message is asked of its producer by the made description, which the finding says.
  - Not foreseen: the number that tells two interactions apart could be one the pact already used, and the pact
    was refused for that too.
- **S1.47 A v1–v4 rule about text is applied to a value that is not text as today's verifier applies it** — **S**,
  found by S6.1b6d. Today's verifier compares the value's JSON text: `null` as nothing at all, `[1,2]`, `100`. So a
  `regex` of `.*` passes `null`, a list and an object, `include` passes a number, a list and an object whose text has
  it, and a `date` of `yyyy` passes the number 2026. The engine fails each as `Expected a string but got null`,
  but for a `regex` on a number or a boolean. *Exit:* a fixture in the verifier corpus has each rule against each
  kind of value, with today's verdicts from both verifiers, and what a contract says instead is a finding. Done
  2026-12-23 (ADR 0144):
  - A rule about text is applied to `legacy:json-text` of a body's value, and of a message's metadata value.
  - 2 fixtures, 61 interactions: the two verifiers agree on each. A contract refuses 16 of the replies, and the
    upgrade reports each rule as `rule-narrowed`.
  - It found S1.49.
- **S1.48 A run says everything that went wrong in it** — **S**, found by S6.1b6d. The TypeScript, JVM and Rust SDKs'
  verification failures leave out the summary's `error`, so a broker with no pacts for the provider fails a test
  with no reason given; Ruby's says it. And a `state-teardown` hook declared `on-failure: fail-exchange`
  fails silently, since the report holds its error for a result it has already printed. *Exit:* each SDK's
  failure has the reason, by a conformance case, and the report prints the hook's. Done 2026-12-23:
  - Every SDK's failure says the summary's `error`, a result's own `error` and its hook, and which hook
    aborted a run and why. Ruby's said only the first two. Two conformance cases hold them to it.
  - A `fail-exchange` with no exchange left to fail is reported as a warning: at a teardown, and before and
    after the run. So is a teardown that answers `unsupported`.
  - Not foreseen: a hook that failed at `after-response` failed nothing, though the specification and the guide
    say it fails the variant. It does now.
- **S1.49 A v1–v4 `contentType` or `boolean` rule on a JSON value is applied as today's verifier applies it** —
  **S**, found by S1.47. For `contentType`, today's verifier detects the type of the value's JSON text, or of the
  octets a string is the base64 of; `janus verify` detects none for a value that is not text, and reads a base64
  string as text. For `boolean`, today's passes the strings `"true"` and `"false"`. *Exit:* a fixture has both rules
  against each kind of value, with the same verdicts from both verifiers. Done 2026-12-23
  (ADR 0145):
  - A `contentType` rule is decided from the octets in every place a pact can have one, not only a JSON value:
    headers, text, binary, XML and form values and multipart files all differed.
  - Not foreseen: a number rule on a message's metadata had today's verdicts the wrong way round, and one on a
    whole text body never passed.
  - 3 fixtures, 192 interactions: the two verifiers agree on each. Today's answer also depends on the MIME database of
    the machine, which `janus verify` does not ask.
  - It found S1.50.
- **S1.50 A contract's `content-type` shape detects more than JSON** — **M**, found by S1.49. Only the JSON component
  detects a type, and a declared or labelled type decides before detection, so a shape of `image/png` passes only
  octets labelled so, and an upgraded pact's can fail the pact's own example. To be decided first: whether a
  built-in component detects common binary types (ADR 0049's tripwire), and what the shape means in a slot whose
  declared type is `application/octet-stream`. *Exit:* the S1.50 entries leave the upgrade ledger, or an ADR says why
  each stays. Done 2026-12-23
  (ADR 0146):
  - A built-in component does: `binary`, which detects by first bytes and decodes nothing. The XML and text
    components detect too, and a detector is told which type is asked about.
  - `application/octet-stream` says no type, so the content is examined.
  - A member that is text is also read as the octets it is the base64 of, so a PNG in a JSON document has a type.
  - 20 of the 41 entries left the ledger. ADR 0146 says why the other 21 stay, and why one is new. Where a pact's rule
    contradicts its own label, `janus upgrade` says that no reply passes the contract.
- **S1.16 Other ecosystems** wait for their SDK in stage 6, or wrap the CLI (S1.13's table is their
  migration note).

**Stage 1b is done when** S1.15's exit holds and a pilot provider in each language has verified from
inside its test suite for a release cycle.

### Stage 2: The consumer engine, and the JS and JVM SDKs — **XL**

The RFC's second migration step: SDKs ship MkII as a new major version.

- **S2.1 The consumer side of the engine, production-hardened** — **L**. Sessions; the HTTP
  component's **server** half rewritten on hyper, serving HTTP/1.1 and HTTP/2 as today's mock server
  does; and the engine, not the SDK, writes the contract's canonical bytes (finding 6): a contract
  crosses the boundary as its text, both ways, and §2.4 says how a number is written
  ([ADR 0063](decisions/0063-carry-a-contract-across-the-engine-boundary-as-its-text-and-pin-how-numbers-are-written.md)). The engine
  keeps its threads, but the kernel starts none itself. It runs its background work (the exchange
  loop, a verification run, a broker publication) through the `background` capability its embedding
  provides, and handling one arrival is a synchronous step a thread-free driver could call. This is
  decided by [ADR 0062](decisions/0062-run-the-engines-background-work-on-threads-its-embedding-provides-and-serve-mocks-with-hyper.md),
  which withdrew the plan's first requirement, an async, thread-free loop, because nothing that runs
  a test uses the WASM embedding it was for.
  *Exit:* 9.1's consumer scenarios run on the new transport. No kernel code but `Threads` calls
  `thread::spawn`, which a test checks, and an embedding without `background` refuses the three
  operations that need it by name. Both SDKs' conformance contracts are byte-identical because
  neither wrote them.
  *Done 2026-11-01*, as ADR 0062 and ADR 0063 decide:
  - The kernel's three threads (a transport's exchange loop, a verification run, a broker
    publication) go through `Background`. `janus` and `janus-engine` register `Threads`, the only
    kernel code that starts one, and `tests/boundary.rs` checks it. `engine/hello` declares
    `background`, and an engine without it refuses `start-transport`, `verify` and
    `publish-contracts` naming `background`, after their documents are checked. Handling an arrival
    is `exchange::handle_arrival`, which waits on nothing.
  - The mock is hyper, on a thread and runtime of its own per served instance, serving HTTP/1.1 and
    HTTP/2 with prior knowledge. The transport interface did not change, and no crate was added.
  - A contract crosses the boundary as its text (`contract-text`, engine-protocol spec §8.9). Both
    SDKs write the engine's text and send pacts unparsed. Each live conformance case's report
    carries the SHA-256 of the contract its SDK wrote, and `check` fails when two differ: all five
    are byte-identical across the TypeScript and JVM SDKs.
  - 9.1's consumer scenarios ran on the new transport, in-process and over the subprocess. Against
    the 2026-10-11 run, a small request costs 37 µs where it cost 33, throughput is 89,000
    requests a second where it was 97,000, and starting a mock costs 240 µs where it cost 150, for
    its thread and runtime.
  - Not foreseen:
    - §2.4 named no spelling for a number or a string. It now does, as the engine already wrote
      them, and `corpora/contracts/` (`numbers/`, `strings/`) pins every byte. Strings went beyond
      the ADR's numbers, for the same reason.
    - A JVM or TypeScript SDK given an older engine through `JANUS_ENGINE` would have reported a
      withheld contract. `finalise` now fails, saying the engine predates `contract-text`.
    - A Janus SDK overwrites the contract, so of several test files recording one pair, the last
      wins. That is S2.11.
    - The cross-SDK check failed on its first CI run: `janus-ipog-v1`'s vertical step took
      uncovered targets in a hashed set's order, so a space could select its covering variants in
      another order on another run, breaking variant-semantics spec §3.7. The targets keep step 1's
      order now, which §3.4 states, and a test selects one space fifty times.
    - "Sessions" had no exit of its own. What hardening they needed came with the background work:
      a task that cannot start stops the transports it would have driven, and stopping a mock frees
      its port before `finalise` answers.
- **S2.2 The consumer's test verdict reaches the engine** — **M**. `report-variant` (ADR backlog;
  findings 4, 5): the engine, not each SDK, withholds a dishonest contract, and per-interaction
  results arrive before the suite ends, so an engine-side failure surfaces in the test that caused it.
  *Exit:* the TypeScript SDK's own withholding logic is deleted; a conformance case fails a suite on
  the variant that failed.
  *Done 2026-11-02*, as [ADR 0064](decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md) decides:
  - `consumer-session/report-variant` carries the test's verdict on a variant once its closure ends,
    and answers with the variant's result: the engine's verdict on the exchange and the test's
    together. One call closes both findings. A variant result carries the report as `test`, and a
    reported failure withholds the contract in the engine.
  - Both SDKs declare `test-verdicts` and report every variant. A variant the engine did not verify
    fails `execute`, or its own JUnit dynamic test, naming the closure's cause, the engine's
    mismatches, or that nothing called the mock. Both SDKs' lists of failed executes are deleted,
    with the error members that exposed them (`failedTests`, `failedInteractions`, `engineWithheld`).
  - Conformance cases `variants/engine-verdict-fails-the-variant` and
    `live/engine-verdict-fails-the-variant` fail a suite on the variant that failed, against the
    scripted engine and the real one; `live/failed-test-withholds-contract` is task 4.6's careless
    client, whose contract the engine withholds though every exchange matched.
  - Not foreseen:
    - An exchange's outcome is recorded after its reply is handed to the transport, so a client can
      hold the response before the engine holds the outcome. A report waits for an exchange of its
      variant still under way, then disarms the variant.
    - The SDKs' lists held more than closures: an `add-interaction` the engine refused withheld the
      contract too. For a host that declared `test-verdicts`, the engine now does that itself and
      `finalise` names each refusal as `refused`. An exercised variant such a host never reported is
      `not-reported`, so an SDK that forgets fails closed.
    - A closure that never calls the mock now fails its `execute`. `live/optional-header-presence`,
      which pins a variant space without exchanging anything, no longer checks how `execute` ended.
    - The JVM SDK learned an interaction's description only once `variants` answered, so a contract
      withheld after `variant-budget-exceeded` named the interaction by its handle. It records the
      description when the handle arrives, as the TypeScript SDK did.
- **S2.3 Plans cached per (handle, variant)** — **S**. Arming a variant recompiles its plan (finding
  28); the cache, and a decision on what a fresh-per-exchange generator means under it. S1.19 decided
  that one (ADR 0048): a reply's generated positions are filled every time it is served, after the
  cached plan and the armed reply, so the cache holds no generated value.
  *Exit:* the 100 KB request scenario in S0.3's trend drops to the small-exchange cost.
  *Done 2026-11-02*, with no new ADR: ADR 0048 had already decided the generator question.
  - A variant's payload, its pinned request plan and its resolved provider state are built the first
    time it is armed and kept on the interaction, by variant id, which names an assignment
    (variant-semantics spec §2.2). Later armings share them, and each transport's arming holds
    shared references, so arming copies no document. A generator's fresh values are still filled
    each time a reply is served, from the shared payload, which is copied only when the reply has
    generators to fill.
  - On the native stack, arming the 100 KB request's variant went from 19,940 µs to 22 µs, below a
    whole small exchange (28 µs). The 100 KB exchange went from 27.9 ms to 9.0 ms, a small arming
    from 11.9 µs to 4.2 µs, and four engines' throughput from 76,000 to 115,000 requests a second.
  - Not foreseen: the arming was copied as well as rebuilt. The plan, the payload and the
    interaction's generator shapes were cloned into every transport's arming, and the payload again
    into each reply, which cost as much as the compile did for a large request.
- **S2.4 Two SDKs rebuilt from the SDK specification** — **L**, in two steps, one per language. Each
  SDK has generated bindings, an idiomatic layer, the test-framework integrations people use, and the
  thinness audit. JUnit 4 is not supported. It is legacy, and a project that still has JUnit 4
  tests can run them beside JUnit 5 ones on the JUnit Platform's vintage engine.
  - **S2.4a JavaScript/TypeScript, with Jest and Vitest** — **M**. Vitest has `pact-janus/vitest`
    today; Jest has nothing.
    *Exit:* one consumer suite and one provider test run under Jest and under Vitest, from ESM and
    from CommonJS. A variant that fails, fails the test that ran it, and a withheld contract fails
    the suite.
    *Done 2026-11-02*, with no new ADR: the Jest integration is the Vitest one's twin.
    - `useJanus` from `pact-janus/jest` creates the suite's `Janus` and runs `finalise` in an
      `afterAll`, as `pact-janus/vitest`'s does. It takes `afterAll` from `@jest/globals`, which
      Jest's runtime gives every module it loads, so it is CommonJS and ES modules alike and needs
      no globals injected.
    - `test/frameworks.test.ts` installs the built package in a scratch project and runs
      `test/frameworks/` there: under Jest 30 from CommonJS and as ES modules, and under Vitest.
      Each runner's own JSON report shows the consumer suite passing and writing its contract. In a
      second suite, the test whose client crashes on the variant without a field fails and the
      other test passes, and the withheld contract fails the file and is not written. The provider
      test passes: pact-js's `Verifier` from CommonJS, the Janus `Verifier` as ES modules and under
      Vitest. The three contracts are byte-identical but for the consumer's name.
    - Not foreseen: Vitest refuses to be `require()`d, so a Vitest test file imports, even in a
      CommonJS project, and "from CommonJS" is Jest's alone.
  - **S2.4b JVM, with JUnit 5 and Spock** — **M**. JUnit 5 has `JanusExtension` and
    `JanusProviderExtension` today; Spock has nothing. This is the proof that pact-jvm becomes one SDK
    among several.
    *Exit:* one consumer suite and one provider test run under JUnit 5 and under Spock 2. A variant
    that fails, fails the test that ran it, and a withheld contract fails the suite.
    *Done 2026-11-02*, with no new ADR: Spock needs no integration of its own.
    - Under JUnit 5, `JanusExtension` and `JanusProviderExtension` were already the integration.
    - Under Spock 2, a specification's `Janus` is a `@Shared @AutoCleanup("finalise")` field, which
      Spock finalises after the last feature, failed or not, so a withheld contract fails the
      specification. A Groovy closure is any of the SDK's functional interfaces, so `execute` and a
      `Verifier`'s states take closures. The SDK has no Groovy or Spock dependency, and its release
      files are unchanged. Spock 2.5 runs on the JUnit 6 platform the build already uses.
    - `FrameworksTest` launches the suites in `io.pact.janus.sdk.frameworks`, which use only the
      public API, under JUnit 5 and under Spock, against the real engine. The consumer suite passes
      and writes its contract. In a second suite, the test whose client crashes on the variant
      without a field fails, naming the variant, and the other test passes; the withheld contract
      fails the suite and is not written. The provider test passes: one dynamic test per interaction
      under JUnit 5, one feature under Spock. The two contracts are byte-identical but for the
      consumer's name.
    - Not foreseen: Spock reports an exception from a call in an `expect:` block as the condition's
      failure, caused by it, so a failed `execute` is the cause of the feature's failure there, not
      the failure itself.
- **S2.5 A compatibility facade** for today's pact-js and pact-jvm DSLs — **L**, so most existing
  consumer tests need only mechanical changes (SDK spec §6's classification). In two steps, one per
  language, as S2.4 is. It is the consumer side's: the provider side's came with S1.15. The facade is
  the hand-written layer most likely to grow matching logic, so it is its own layer in each SDK's
  `thinness.json`, with its own budget, and a `kept`/`adapted`/`dropped` verdict per old primitive is
  published as each language's migration note. Both steps follow S2.11, since both example suites
  have several test files.
  - **S2.5a pact-js** — **M**. The `PactV3` and `PactV4` HTTP builders, GraphQL, XML and multipart
    bodies, and `MatchersV3`, in the TypeScript SDK's `facade` layer, beside S1.15's provider API.
    [ADR 0066](decisions/0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md)
    decides where the conversion lives: the facade records the FFI calls pact-js's builders make,
    and `add-interaction` converts them as `janus upgrade` converts a pact. The message consumer API
    is S2.5c, and pact plugins are refused by name (ADR 0045).
    *Exit:* pact-js's consumer example suites run on the facade, but for the message one (S2.5c) and
    the plugin one; each records the contract `janus upgrade` writes from the pact pact-js wrote.
    *Done 2026-11-03*, as ADR 0066 decides:
    - `pact-janus/pact` exports pact-js's names, consumer and provider: `Pact` (`PactV4`), `PactV3`,
      `Matchers`, `XmlBuilder`, `SpecificationVersion`, and S1.15's `Verifier`. The matchers are
      pact-js's integration JSON, unchanged. The builders, HTTP and GraphQL, record the `pact_ffi`
      calls pact-js's make, in its order. `consumer-session/add-pact-interaction` makes them, with
      the integration JSON, XML builder and multipart handling ported from `pact_ffi` into
      `engine/kernel/src/legacy/builder/`, and converts the interaction as `janus upgrade` converts a
      pact. The kernel's tests replay each example's calls and compare the interaction they build with
      the pact pact-js wrote.
    - pact-js's http, matchers, provider-state, graphql, xml and multipart consumer tests run in
      `sdks/typescript/test/examples`, their imports changed and their clients on `fetch`. Each
      records the interaction `janus upgrade` makes of pact-js's pact, its recorded variant too, but
      for multipart's boundary. Each provider test verifies the recorded contract as well: GraphQL's
      and XML's verify, and the other four fail only on S3.4's `Content-Type`, as their upgraded
      pacts do in S1.1's ledger. The plugin example is refused by name (`usingPlugin`), and the
      message one is S2.5c's.
    - [`consumer-test-migration.md`](consumer-test-migration.md) gives each primitive's verdict, as
      the conversion decides it (SDK spec §6.3). The facade layer's budget went from 300 to 1,200
      code lines: pact-js's builder surface is wide, though no method does more than record a call.
    - Not foreseen:
      - `add-interaction` could not take a second form: relaxing its required `interaction` is a
        change the protocol's compatibility check refuses. `add-pact-interaction` is a new operation.
      - A base variant chosen by `base-only` pins every dimension, and a pinned `min` admits exactly
        `min` elements (ADR 0024), so a recorded `eachLike` demanded one element where pact-js's
        demanded one or more. A converted interaction's selection is `upgrade`'s instead: `base`,
        pinning nothing.
      - Shapes cannot always give the example back: `eachKey`'s `each-entry` generates no entry, the
        XML example's `eachLike` no `book`, and a multipart request body has no shape. A converted
        interaction is served its own example, decoded as a reply is, and records it as `upgrade`
        does, so a verifier replays the request today's verifier sends.
      - pact-js's `XmlBuilder` writes its `Map` of attributes as `{}`, so its pacts lose an element's
        attributes. The facade keeps that, so it records what pact-js's pact holds.
  - **S2.5b pact-jvm, for JUnit 5 and the Java DSL** — **L**. Most pact-jvm consumers write the Java
    DSL under JUnit 5, so that is this step, and the rest of pact-jvm's consumer surface is S2.5d.
    It covers the `PactDslWithProvider` chain (states, requests, responses, form posts, file
    uploads), `PactDslJsonBody`, `PactDslJsonArray`, `PactDslJsonRootValue`, `PactDslRootValue` and
    the `LambdaDsl` over them, `PactXmlBuilder`, `MessagePactBuilder`, and the JUnit 5 consumer
    extension (`PactConsumerTestExt`, `@Pact` methods, `@PactTestFor` with one provider or several,
    the injected `MockServer`, and the messages a message test is handed). They go in a `facade`
    layer the JVM SDK's `thinness.json` does not have yet. pact-jvm's JUnit 4 consumer support
    (`PactProviderRule`, `@PactVerification`) is `dropped`, migrating to JUnit 5, since JUnit 4 is
    not supported (S2.4).
    [ADR 0070](decisions/0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md)
    decides how the Java DSL reaches the engine: the facade ports it, building the example, rules and
    generators pact-jvm builds, and submits them as `add-pact-interaction` calls. Migrating replaces
    `au.com.dius.pact.` with `io.pact.janus.facade.` in a suite's imports. The JSON body DSL may
    become a step of its own if this one proves too big.
    *Exit:* pact-jvm's JUnit 5 consumer tests (`consumer/junit5` at 4.7.8) that are written in Java
    and use these DSLs run on the facade. Each records the contract `janus upgrade` writes from the
    pact pact-jvm wrote. Excepted are the tests that ask for TLS or name a mock server implementation,
    which are refused by name (ADR 0066 decision 6), and those S2.5d holds.
    *Done 2026-11-05*, as ADR 0070 decides:
    - `sdks/jvm/facade` is the facade's jar: pact-jvm's rule and generator model, the
      `PactDslWithProvider` chain, `PactDslJsonBody`, `PactDslJsonArray`, both root values,
      `PactXmlBuilder`, `FormPostBuilder`, `MessagePactBuilder` with `MetadataBuilder`, the
      `LambdaDsl` classes (pact-jvm's own Java, its package changed) and `PactConsumerTestExt`. The
      SDK's `Engine` lets it send frames. Its layer is budgeted at 9,600 code lines.
    - 28 of pact-jvm's Java `consumer/junit5` test classes are ported with only their imports changed, beside
      test-only stand-ins for pact-jvm's internal `SimpleHttp` and `JsonParser`. The
      `compareContracts` task compares each contract they write with `janus upgrade` of the pact
      pact-jvm 4.7.8 wrote (`src/test/resources/pact-jvm/`), as documents, and every one matches but
      two, each recorded with its reason.
    - Four tests waited on S2.16, and `OkHttpTest` on S1.38 too. Both have landed, and all four run.
      Of the module's other Java tests, the two that ask for TLS and the one that names a mock server
      implementation are refused by name, and the six on pact-jvm's V4 `PactBuilder` are S2.5d's.
    - [`consumer-test-migration.md`](consumer-test-migration.md)'s pact-jvm section gives each
      primitive's verdict: the extension and its annotations, the builders, and the matchers, as the
      conversion decides them. JUnit 4's consumer support is `dropped`, as are the refused calls.
    - `release-check/` adds `janus-facade` from the release files and runs a pact-jvm consumer test on
      it, and the `jvm-sdk` change file is its changelog entry. The facade needs `with_binary_body`
      and `with_generators`, which v0.4.4 predates, so the release waits for the engine's next pin.
    - Not foreseen:
      - pact-jvm hands a message test the message as its builder built it, with its examples and
        their own types (a `10L` stays a `Long`), so the facade does too (ADR 0070 decision 5, as
        amended).
      - pact-jvm's own tests use regex matchers with no example, so the facade draws one from the
        pattern as pact-jvm does, from a generator seeded by the pattern (ADR 0070 decision 3, as
        amended).
      - pact-jvm's mock serves a body as it was written, and tests compare its text, so a converted
        interaction's body that no generator fills is served as the octets the library wrote
        (ADR 0066 decision 4, as amended).
      - pact-jvm's JSON type is Apache's `application/json; charset=UTF-8`, which most of its users'
        clients send. The engine compares a `Content-Type` as written, so consumer tests fail that
        pass today: S2.16 brings S3.3's media-type half and S3.4 forward.
      - An IPv6 mock's `base-url` had no brackets.
      - Writing the migration note found `MetadataBuilder`'s `dateExpression`, `timeExpression` and
        `datetimeExpression` unported, which no ported test calls. They are ported now.
      - pact-jvm's `unorderedArray` and its bounded forms write an `ignore-order` rule, which neither
        the engine nor today's Rust verifier has. `janus upgrade` makes the array an `each-like` and
        reports nothing, where a rule it cannot map should be `rule-unmapped`. It is S2.17, and the
        migration note's row is `dropped`.
  - **S2.5c pact-js messages** — **S**, after S2.12 and S2.14. `addAsynchronousInteraction`,
    `addSynchronousInteraction`, `MessageConsumerPact` and the body handlers, in the facade, as the
    message calls pact-js makes (ADR 0066 decision 1). pact-jvm's message pacts are S2.5b's, on the
    same S2.12 and S2.14.
    *Exit:* pact-js's message consumer example runs on the facade, and pact-js's message provider
    example verifies the contract it records.
    *Done 2026-11-04*, on ADR 0066 decision 1's open vocabulary:
    - `add-pact-interaction` takes the `pact_ffi` calls pact-js's message builders make, ported from
      `pact_ffi`'s message branches at the commit S2.5a ported from. A first step `new_async_message`
      or `new_message` begins an asynchronous message, and `new_sync_message_interaction` a
      synchronous one. `message_expects_to_receive`, `message_given`, `message_with_contents` and
      `message_with_metadata_v2` build them, and `with_body`, `with_binary_file` and
      `with_matching_rules` apply as the FFI's message branches do. A call for another kind of
      interaction is refused, but for `message_with_metadata_v2` on a synchronous message, which the
      FFI ignores and pact-js's synchronous builder makes anyway. The kernel replays the example's
      calls and builds the interaction pact-js's pact holds, and `tests/pact_interactions.rs` hands
      its message over `serve-variant` and records what `upgrade` makes of the pact.
    - `pact-janus/pact` has `addAsynchronousInteraction`, `addSynchronousInteraction`,
      `MessageConsumerPact` and the four body handlers (`src/facade/message.ts`). A test is handed
      the message in the form pact-js hands it: a JSON body as its document, any other as text, and a
      synchronous message's halves as `Buffer`s. The facade reads JSON by its content type, as
      pact-js's `reify` does, because it reproduces pact-js's surface.
    - `test/examples/messages.test.ts` runs the example's consumer test, which records what
      `janus upgrade` makes of S1.7's `messages/pact-js-order-placed`, and its provider test, which
      verifies that pact and the recorded contract.
    - [`consumer-test-migration.md`](consumer-test-migration.md) gives each message primitive's
      verdict. The facade layer's budget went from 1,200 to 1,550 code lines, for the message builders.
    - Not foreseen: a served example's octets are their base64 text, in a message's `parts` and in an
      HTTP mock's reply, since a generated payload is a JSON document. S2.5a's binary replies have it
      too. It is S2.15, and the facade's binary message test expects it to fail until then.
  - **S2.5d The rest of pact-jvm's consumer DSLs** — **M**, split from S2.5b, and **not** a stage 2
    exit condition. It covers the Groovy `PactBuilder` and `PactMessageBuilder` (`consumer/groovy`),
    which pact-jvm's Spock users write, and its Spock extension (`consumer/spock`). It also covers
    the Kotlin DSL (`consumer/kotlin`) and the rest of pact-jvm's V4 `PactBuilder`, whose plugin calls
    S5.2f4 ported (`expectsToReceiveHttpInteraction`, its HTTP and synchronous message builders, an
    injected `V4Interaction.SynchronousHttp` with its contents, and `MultipartBuilder`), and the `consumer/junit5`
    tests written in Groovy or Kotlin. Each goes on S2.5b's facade, translating to the same
    `add-pact-interaction` calls. If it lands after S2.9, it lands in pact-jvm's repository.
    *Exit:* the rest of pact-jvm's `consumer/junit5` tests, and its Groovy and Spock consumer tests, run
    on the facade, but for those refused by name.
- **S2.16 Content types compared as media types** — **M**, S3.3's media-type half and S3.4,
  brought forward by S2.5b. pact-jvm's builders write `application/json; charset=UTF-8`, and most of
  its users' clients send a `Content-Type` with a charset the pact does not name. Today's mocks and
  verifiers compare it as a media type, and the engine compares it as written, so consumer tests that
  pass today fail on the facade. `http:media-type` is S3.3's namespaced operator, which the HTTP
  component contributes, and `upgrade` stops narrowing a pact's `Content-Type` to its text (S3.4).
  List-valued headers stay in S3.3. An ADR decides the operator's semantics against today's mocks.
  *Exit:* the four `consumer/junit5` tests S2.5b's build excludes for it run; the pact-js examples'
  provider tests and S1.1's upgrade ledger lose their `Content-Type` entries.
  *Done 2026-11-05*, as [ADR 0071](decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md) decides:
  - The built-in HTTP component runs `http:media-type`, whose member `type` is the media type
    expected: the same type and subtype, in any case, and each of its parameters with an equal value,
    others allowed. It is `legacy:header-value`'s comparison, but for case with no parameters, which
    RFC 6838 makes insensitive.
  - `janus upgrade` writes a `Content-Type` with no rule as `http:media-type`, in a request, a response
    and a message's metadata, and the interaction requires `http`. Its finding is a `rule-narrowed`
    note, as `http:status-class`'s is.
  - `corpora/shapes/http-media-type/` and its `-mismatch` twin pin the operator; `corpora/contracts/`
    pins the upgraded bytes. A pact's own header still compiles to `legacy:header-value`, and
    `upgrade_agreement.rs`, which runs every legacy case both ways, lost its two `Content-Type`
    disagreements (`v3-xml-body`, `v3-message`).
  - S1.1's upgrade ledger lost its 16 S3.4 entries, and the harness agrees on every other verdict.
    The pact-js examples' provider tests verify the contracts their consumer tests record, and three
    of S2.5b's four excluded tests run: `OkHttpTest` waits on S1.38 alone.
  - [`consumer-test-migration.md`](consumer-test-migration.md)'s message `contentType` row is
    `kept`.
- **S2.17 A v1–v4 rule `upgrade` cannot map is reported** — **S**, found by S2.5b. A v1–v4 rule the
  pact model reads as a plugin's, such as pact-jvm's `ignore-order` (`unorderedArray`), reaches
  `janus upgrade` on an array, which makes the array an `each-like` of its first element and reports
  nothing. Today's Rust verifier fails the rule as a plugin it does not have, so the contract passes a
  reply that today fails. Contract-file spec §8.2 says a rule with no shape equivalent is a
  `rule-unmapped` finding, never a silent guess, on an array as anywhere else.
  *Exit:* a corpus case upgrades an `ignore-order` rule with a `rule-unmapped` finding, and S1.1's
  harness has a fixture for it with no upgrade-ledger entry, or one naming the ADR that decides it.
  *Done 2026-11-08*, as [ADR 0073](decisions/0073-name-a-rule-nobody-implements-as-the-pact-components-operator-and-fail-by-it.md) decides:
  - `janus upgrade` writes a rule `pact_models` reads as a plugin's, in a pact that names no plugin, as
    the `pact` component's operator of the same name, its configuration as members:
    `{ "shape": "pact:ignore-order", "min": 1, "example": [...] }`. Nothing provides it, and no
    requirement is written, so it fails its interaction by name, as today's verifier and `janus verify`
    fail the pact, and the rest of the contract verifies. It is `rule-unmapped`, once, where the rule
    is, on an array or a scalar. As one alternative of an `OR` beside others it never matches, and is
    left out.
  - `corpora/legacy/v4-ignore-order-mismatch/` fails the rule on the direct path, and the upgrade
    agreement test reaches the same verdict on its contract. The mismatches differ, so it is not an
    `upgrade-` case: the finding and the operator are pinned in `engine/kernel/tests/upgrade.rs`.
  - S1.1's fixture `matching-rules/ignore-order` has pact-jvm's four forms, answered in the pact's
    order and in another. Today's verifier, `janus verify` and the upgraded contract agree on every
    one, with no ledger entry.
  - pact-jvm's `ArrayUnorderedTest` puts `unorderedArray` in a request, which the facade's mock now
    refuses by name. It is no longer ported, as the tests that ask for TLS are not, and the migration
    note's row says to rewrite with `eachLike` or `arrayContaining`.
  - Not foreseen: the fixture's `OR` of `ignore-order` and `type`, which today passes by `type`, fails
    `janus verify`. Any `OR` whose first alternative fails does. It is S2.18, and the fixture's
    entries in both ledgers name it.
- **S2.18 A failed alternative of an `OR` that passed is not a mismatch** — **S**, found by S2.17.
  The legacy compiler makes a v1–v4 `combine: "OR"` a `flow:or`, which succeeds when any alternative
  does (plan-grammar spec §2.4). But the interpreter's outcome collects every error in the executed
  plan, the failed alternatives' included, so `janus verify` fails a value its `OR` admits whenever an
  earlier alternative failed. Today's verifier passes it. XML's `notEmpty` (`flow:or` over children
  and text) has the same flaw. The outcome should collect what an `OR` that passed ran no further,
  and every alternative's mismatch when it failed.
  *Exit:* corpus cases in which an `OR`'s first alternative fails and a later one passes, from a pact
  and on XML text with no children, both matched; the S2.18 entries for `matching-rules/ignore-order`
  leave both ledgers.
  *Done 2026-11-08*:
  - The outcome collects nothing under a `flow:or` that passed. Its failed alternatives stay in the
    executed plan, which `explain --executed` shows, and plan-grammar spec §2.4 says they are not
    mismatches. A `flow:or` that fails still reports every alternative's.
  - `corpora/legacy/v3-or-first-alternative-fails/` and `v3-xml-not-empty-text/` match, and fail
    without the change; `v3-or-every-alternative-fails-mismatch/` reports both alternatives.
  - The two S2.18 entries leave both ledgers, and the whole S1.1 corpus moved no other verdict.
  - The upgrade agreement test lists `v3-or-first-alternative-fails` as a known difference: `upgrade`
    keeps an `OR`'s first rule and reports `rule-combination-or` (contract-file spec §8.2), so its
    contract fails what the pact now passes.
- **S2.6 The conformance suite extended** — **M**, to the things it does not cover (conformance
  report §7.2): the test-framework integrations, the facade, and per-language refusals (ADR 0019).
  *Exit:* every facade primitive classified `kept` has a conformance case.
  *Done 2026-11-09* ([ADR 0076](decisions/0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md)):
  - A case may name a subject: a test in one language, beside the case, for a spelling data cannot
    carry. A TypeScript subject's exported functions are its tests; a JVM subject is a JUnit class the
    driver compiles and runs through the JUnit Platform. The expectation stays data: each test's
    outcome, the contracts written, what was printed, the engine's log, and a scripted engine's frames.
  - A `facade` case belongs to a facade `conformance/facades.json` names, with the language that ships
    it, and is run by that SDK alone: `check` holds each report to the cases its language runs. The
    verdicts are the migration notes' rows, which the lint reads: a `kept` row no case names fails it.
    The behavioural specification's `facade` arrays, which disagreed with the provider note on four
    spellings, are gone.
  - 30 facade cases, 18 of pact-js's and 12 of pact-jvm's, cover the notes' 98 `kept` rows. Each pins
    the contracts its facade recorded, captured by its language's record mode and read against its
    rows, so a rule that stops converting exactly fails it. `translation/regex-flags-refused` is the
    first per-language refusal, `shape.regex.flags-refused`, with a subject in each language.
  - Not foreseen: in both facades, a test that threw without calling the mock printed nothing beside
    its error, since a failed report hid `not-exercised`. A result now also says `exercised: false`
    (engine-protocol spec §8.2), and both print the missing request, as pact-js and pact-jvm do.
  - Not foreseen: a multipart body `pact_ffi` builds converts with `body-not-parsed`, since its type
    names no boundary. Reading the header's is not enough on its own: a text part's type cannot then be
    checked from its octets, and pact-js's own multipart example fails. PactV3's multipart calls join
    `multipartBody`'s row, `dropped`, and S2.20 reads them.
  - The cases corrected rows: pact-jvm's `body(JSONObject)` and `ContentType` overloads, which the facade
    does not take, are a `dropped` row; `withContent` takes no bytes, in pact-jvm or the facade; an
    `and(...)` whose rules none subsumes, and a `PactDslRootValue` with no `Content-Type`, convert with a
    loss and are `dropped`; `nullValue`, `eachValueMatching` and `bodyMatchingContentType` say what they
    convert to; a `state-unhandled` warning is in the report on standard output (ADR 0059); and the
    `Content-Type` paragraph had its direction backwards.
  - The Janus DSL's own test-framework integrations are S2.19.
- **S2.19 The Janus DSL's test-framework integrations in the conformance suite** — **M**, deferred by
  S2.6 (ADR 0076 decision 6). That a framework's hook finalises the session, that a failed test fails
  its variant, and that a withheld contract fails the suite are each SDK's own tests today (S2.4a's
  `frameworks.test.ts`, S2.4b's `FrameworksTest`). Cases with a subject per language and framework,
  Jest and Vitest, JUnit 5 and Spock, need drivers that run the framework as a user's project does.
  *Exit:* every integration a `STYLE.md` names has a case, and both SDKs pass them.
  *Done 2026-11-09* ([ADR 0078](decisions/0078-run-a-test-framework-integrations-conformance-cases-in-a-project-of-their-own.md)):
  - A `framework` case is a scenario an integration must pass. Its subjects are keyed by framework,
    each a test file as that framework's users write one. `conformance/frameworks.json` names the five
    frameworks, `jest-commonjs`, `jest-esm`, `vitest`, `junit5` and `spock`, with each one's language
    and the style-guide sections that describe it. The lint fails a framework no case names, and
    `check` holds each report to the framework cases with a subject in its language.
  - Each driver runs a subject in a project of its own, through the framework's own runner, in a
    process of its own, so the contract goes to the default `contracts` and the after-all hook is the
    framework's. The TypeScript driver installs the built package and runs Jest's and Vitest's command
    lines with their JSON reporters. The JVM driver compiles a class with `javac`, or a specification
    with Groovy's compiler, and runs the JUnit Platform's launcher in a forked JVM.
  - There are five cases with 17 subjects. A consumer suite, a suite whose contract is withheld, and a
    provider test run in all five frameworks. JUnit 5's test per variant and `JanusProviderExtension`'s
    test per interaction run in JUnit 5 alone. The consumer suite's contract has the same bytes from all
    five frameworks in both languages, held there by the reports' digests.
  - The cases fail when an integration does not finalise: with `finalise` taken out of Vitest's
    `useJanus`, or out of `JanusExtension`, the consumer suite and the withheld suite fail for that
    framework alone.
  - The SDKs' own framework tests keep only what one subject cannot show (ADR 0078 decision 6). Those
    are test files run at once merging into one contract (S2.11), and pact-js's verifier under Jest.
    The JVM build no longer compiles Groovy itself: Spock is a test dependency the driver compiles with.
- **S2.20 A multipart body `pact_ffi` built, read by its header's boundary** — **M**, found by S2.6.
  `pact_ffi` writes a multipart body's type as `multipart/form-data`, without the boundary its
  `Content-Type` header names, so `upgrade`, and the facades, which convert as it does, assert nothing
  about its parts (`body-not-parsed`). Taking the header's boundary is not enough on its own: a part's
  `content-type` check then runs on the part's octets, text is not detected from octets
  (component-interfaces spec §6.5), and a text part pact-js's mock accepts is refused. A part's type is
  read from its own label, as ADR 0049 reads a slot's, and an ADR decides it.
  *Exit:* pact-js's multipart example and `facade/pact-js-v3`'s upload record their parts and run, and
  the multipart row of `consumer-test-migration.md` is `kept`.
  *Done 2026-11-09* ([ADR 0077](decisions/0077-match-a-multipart-parts-content-type-against-its-own-label.md)),
  but for the row's verdict:
  - A multipart body whose type names no boundary is split at the one its `Content-Type` header names,
    as today's verifier splits it (`get_multipart_boundary`). `corpora/legacy/v4-multipart-boundary-on-header/`
    and its `-mismatch` twin pin it, and fail without the change; the upgrade agreement test runs both
    through their upgraded contracts too.
  - The content interface has an optional `content/label` operation: the component that decodes a slot
    says what a member of its document is labelled. The multipart component answers a part's own
    `Content-Type` for its body. On the contract path, `match:content-type` on a member reads that label
    before detecting (`engine/kernel/tests/multipart_part_types.rs`), as it reads a whole slot's. The
    v1–v4 path still sniffs.
  - pact-js's multipart example runs and records what `janus upgrade` makes of pact-js's pact, parts and
    all; `facade/pact-js-v3` pins its upload's parts, request and response, and reads the reply as a
    multipart body.
  - Not as the exit said: the row is `adapted`, as it was before S2.6, and not `kept`. ADR 0066 decision
    7's two differences stand (a boundary derived from the part, and the part's type the one given), and
    a `kept` row behaves as today.
  - Not foreseen: on the v1–v4 path, a multipart reply's text part with a `contentType` rule still
    fails where today's verifier sniffs `text/plain`. No fixture has one, since `pact_ffi` builds request
    bodies; ADR 0049's tripwire covers it.
- **S2.7 The rename, when the name is decided** — **S**, blocked on §7.1 (S0.9), and **not** a stage
  2 exit condition: if the answer has not come, stage 2 ships its major version under the codename.
  When it comes, S0.5's rehearsed change runs for real, and the persisted identifiers follow S0.5's
  dual-spelling rule for one major version, so contracts and components published under the codename
  stay readable and are never republished. Converted and recorded contracts may therefore be published
  to a shared broker before the rename.
- **S2.8 Secrets in recorded contracts** — **S**. A consumer test that sends a real token records it.
  The lifecycle-hooks redaction rules extend to the recorded contract and to `explain --executed`
  output, and the SDK specification says which headers and members are redacted by default.
  *Done 2026-11-08* ([ADR 0074](decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)):
  - A transport declares which members carry credentials (`credential-members`, component-interfaces
    spec §5.8). The HTTP transport's are the request's `authorization`, `proxy-authorization` and
    `cookie` headers and the response's `set-cookie`. The kernel names none.
  - A contract the engine writes records each one's values and examples as `"[redacted]"` (a number
    `0`, a boolean `false`), an `equality` there as a `type`, and lists the paths under `redacted`
    (contract-file spec §5.6). An interaction with no credential is written as before. `upgrade/pact`
    does the same, reporting `value-redacted`; `add-pact-interaction` is redacted by its session.
  - A consumer session's `config.redaction` is `{ add, keep }`: `keep` records a fixed token as it
    is. Both SDKs' `janus` options take it and pass it as written (conformance case
    `lifecycle/redaction-in-create`); the SDK specification says what is redacted by default.
  - A verifier sends what was recorded. A failed result lists, as `redacted`, the redacted request
    members no `before-request` hook replaced, and the report says how to supply them.
  - No report repeats a value found under a credential member: mismatches, executed plans, the plan
    beside them, `explain`'s `text` and `executed`, and a consumer session's mismatches. Lifecycle-hooks
    spec §7.3 says so.
  - `corpora/contracts/redacted/` pins how a redacted contract is written, and
    `engine/kernel/tests/redaction.rs` covers recording, keeping, the mock, `explain` and a run. S1.1's
    harness moved no verdict: its two fixtures with an `Authorization` header replace it with `--header`.
- **S2.9 The SDKs graduate** (ADR 0027) — **M**. The TypeScript SDK moves into pact-js and the JVM
  SDK into pact-jvm, each as that package's next major version, with its conformance driver, its
  thinness classification and its generated bindings, running S0.11's gates against the pinned engine
  release from its new home. This repository keeps no SDK source afterwards; the demo consumes the
  published packages. If a maintainer group declines the graduation, the SDK gets a repository of its
  own under the Pact organisation (ADR 0027's tripwire).
  *Exit:* both SDKs' CI is green in their new repositories against a released engine, the published
  packages pass the conformance suite, and `sdks/` here holds only `bindings.json` and the README that
  says where they went.
- **S2.10 XML text as written, in Janus contracts** — **M**, Janus-only behaviour. The `xml` component
  reads an element's text as today's verifier does: each text node trimmed, then joined (ADR 0039
  decision 2). `sxd-document` reads a CDATA section as one more text node, so its contents are trimmed
  too. That is right for a v1–v4 pact, whose verdict depends on it. In a Janus contract it loses
  whitespace that XML counts, and the literal contents of a CDATA section, and a mock cannot serve
  either. The component keeps text as written, with each text node and CDATA section apart. The legacy
  compiler then trims each node and joins them itself, so no v1–v4 verdict moves. That needs a parser
  that reports CDATA, or a scan for it, accepting exactly the documents `sxd-document` accepts. It
  changes what `#text` means in a contract, so it lands before contracts with XML bodies are published,
  and `janus upgrade` (S1.25) shapes a pact's XML text so that whitespace still does not count. An ADR
  amends ADR 0039 decision 2, and decides whether `encode` writes a CDATA section back as one.
  *Exit:* corpus cases in which a contract's XML text with surrounding whitespace, and a CDATA section
  with it, matches only text written the same way; the legacy harness and S1.1's verdicts unchanged;
  S1.25's XML cases still reach their pact's verdict.
  *Done 2026-11-08* ([ADR 0075](decisions/0075-keep-xml-text-as-written-beside-the-text-todays-verifier-reads.md)):
  - An element's `#text` is its text as written: every text node joined, a CDATA section as its
    contents, nothing trimmed. Text that only indents child elements is not text, so a pretty-printed
    body and a compact one decode alike (component-interfaces spec §6.1).
  - Beside it, `#trimmed` is today's reading: each text node trimmed, then joined. `sxd-document` makes
    a CDATA section and every reference a node of its own, so `<a>1 &lt; 2</a>` reads `1<2`. That is
    why the legacy compiler needs a member of its own, not text joined as written. The legacy compiler
    and `janus upgrade` compare `#trimmed`, so no v1–v4 verdict moved. A pact's generator on text fills
    an optional `#text` that upgrade adds beside it, since `encode` writes `#text`.
  - No second parser was needed: `sxd-document` already reports each text node untrimmed, CDATA
    contents included. Only knowing which node was CDATA would need one, and `encode` writes CDATA
    contents as escaped text, which every XML reader reads as the same characters.
  - `corpora/shapes/xml-text-as-written/` and its `-mismatch` twin are the exit's cases.
    `engine/kernel/tests/xml_text.rs` shows a mock serving text as written, and a CDATA request body
    matching only text written as its contents are. The legacy XML corpus cases changed only in naming
    `#trimmed`, and `v3-xml-body/` gained a reply item with whitespace around its text. The legacy
    harness passes, S1.25's XML cases reach their pact's verdict, and S1.1's verdicts are unchanged.
- **S2.11 Contracts from several test files, merged** — **M**, split from S2.1 by ADR 0063. pact-js
  and pact-jvm merge every test file's interactions into one pact file, under a file lock, unless told
  to overwrite. A Janus SDK writes one contract per session and overwrites, so when several test files
  record one consumer and provider, which Jest, Vitest and Gradle run in separate workers or processes,
  the last one written wins and the others' interactions are lost. Merging decides which interactions
  are the same and what a conflict is, which is logic an SDK must not own. So the engine's host writes
  the file and merges into it, behind a capability as `config-loading` is, and the SDK names the path.
  An ADR decides the identity of an interaction, the conflict rule, the lock, and whether overwriting
  stays an option. It lands before S2.5, whose example suites have several test files.
  *Exit:* two Vitest files in separate workers, and two JUnit classes in separate forks, write one
  contract holding both files' interactions, byte-identical to recording them in one file; an
  interaction recorded differently by two files fails, naming it.
  *Done 2026-11-02*, as [ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md) decides:
  - `finalise` takes `write: { path, mode? }`, and the engine's host writes the file, behind the
    `contract-writing` capability. The host only opens, locks, reads and writes
    (`cli/src/contract_files.rs`, an operating-system lock held from reading to writing). What to
    write is the kernel's (`contract::files`, `contract::merge`): interactions joined by contract-file
    spec §4.2's identity. One recorded differently, or another pair's file, is `contract-conflict`,
    naming each interaction, and the file is left as it was. `mode: "overwrite"` replaces the file,
    and a withheld contract writes nothing.
  - Both SDKs name the file, `<contract directory>/<consumer>-<provider>.janus.json` made absolute,
    and write none. Each has an option to overwrite it (`overwriteContract`,
    `JanusOptions.withContractOverwrite`).
  - `test/frameworks.test.ts` runs Vitest files in workers of their own. Two recording one consumer
    and provider merge into one contract, byte-identical to a third file recording both into another
    directory, and of two recording 'create an order' differently, the second to finish fails, naming
    it. `FrameworksTest` does the same with JUnit classes run at once, each with an engine process of
    its own. The kernel's tests merge sessions in both orders, and the writer's own race sixteen
    threads on one file.
  - Not foreseen:
    - §2.4 wrote `interactions` as submitted, so a merged file's bytes would have depended on which
      worker finished first. Every contract's interactions are now in identity order, recorded and
      upgraded alike. S1.1's harness had found an upgraded contract's verdicts by index, and now
      finds them by description.
    - The demo records its contract twice in one directory. The widened interaction's states differ,
      so it is another interaction, and the first run's stayed in the file beside it. The demo's
      consumer now clears its contract directory in a Vitest global setup, as ADR 0065 says a run
      should.
    - "Separate forks" are JUnit classes run at once in one JVM here. The writers are the classes'
      engine processes, which are separate either way.

- **S2.12 Message interactions in a Janus contract** — **M**, S6.2's core brought forward, since
  S2.9 graduates the SDKs into pact-js and pact-jvm and their message users must be able to move. A
  contract has no message form, so `janus upgrade` drops a message interaction (ADR 0046), `janus
  verify` cannot replay one from a contract, and a consumer session cannot hand one to a test. The
  contract-file spec gains an emissive `message` interaction, its parts the message transport's
  (`metadata`, `body`). `upgrade` converts v3 messages and v4 asynchronous and synchronous messages.
  `janus verify` asks a contract's message of the `produce-message` hooks, as it does a pact's. For an
  emissive interaction with nothing bound to deliver it, `serve-variant` answers with the message, and
  the host hands it to the test and reports the verdict (ADR 0064).
  *Exit:* S1.1's message fixtures upgrade with no `interaction-dropped` finding and verify as their
  pacts do; a consumer session records a message interaction a provider then verifies.
  *Done 2026-11-04*, as [ADR 0067](decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md) decides:
  - A message is an emissive interaction whose `message` part has `metadata` and `body`; a synchronous
    message also has a `request` part. `janus upgrade` converts v3 messages and v4 asynchronous and
    synchronous ones: the metadata member by member, a `contentType` with no rule as `equality`
    (`rule-narrowed`, as a header), the contents as a body of their type, and today's type check on
    the metadata, as an `optional` pattern when the pact names no `contentType`
    (`body-type-on-metadata`). A second response is `responses-dropped`.
  - `janus verify` asks for a contract's message through its `produce-message` hooks, with today's
    `pact-message` request built from the contract, so the default producer, `--transports` and the
    SDKs' message producers work unchanged. A produced message's metadata `contentType` is read as its
    body's label, else its own, else what its octets are detected as.
  - `serve-variant` for an emissive interaction with no transport of its kind started answers
    `{ parts }`, the variant's message as a transport would carry it, and the variant is exercised;
    `report-variant` decides it. With one started it is `operation-unsupported` (S6.2).
    `engine/kernel/tests/message_interactions.rs` records a message with two variants, hands each its
    message, and verifies the contract through a producer.
  - Every S1.1 message fixture upgrades whole, so the harness verifies their contracts too: 1194
    upgraded verdicts, of which 1146 agree and 48 are known. The 20 new ones are the pending message (ADR 0051)
    and `messages/pact-jvm-synchronous` (ADR 0067); every other message fixture verifies as its pact
    does. The corpus has `upgrade-message/` and its mismatch twin, and the two-path agreement test
    takes message cases: `v3-message` disagrees, on its narrowed `contentType`.
  - Not foreseen:
    - A `Pact-Message-Metadata` header is written over the reply's `Content-Type` in the metadata, so
      a relabelled body passed a check on the metadata's own `contentType`. Reading it as today's
      verifier reads a message's type, label first, closed it.
    - Today's synchronous request carries the pact's `matchingRules`, and S1.1's provider recognises
      it only with them. A contract has none to send, which is the deliberate difference.
    - A synchronous request recorded as text would have been sent as a string. It is written as a v4
      pact writes contents: JSON as its value.
  - Left out: building a message in either SDK, and handing it to the closure (S2.14); delivering a
    message through a transport (S6.2).
- **S2.13 Several interactions armed at once, and an interaction served more than once** — **M**.
  Engine-protocol spec §8.2 lets several interactions be armed at once, but a transport holds one
  arming, and its first request ends it. A pact-js `PactV3` test adds several interactions before one
  `executeTest`, and a client may call one endpoint twice. pact-jvm's `@PactTestFor` with several
  `pactMethods` does the same. The exchange loop matches an arrival against every armed interaction,
  as today's mock server does, and keeps an arming until its variant is reported.
  *Exit:* a facade test with two interactions, and one calling an interaction twice, pass, and one
  that never calls an armed interaction fails, naming it.
  *Done 2026-11-04*, as [ADR 0069](decisions/0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md) decides:
  - Each transport holds every arming of its kind, in the order armed, each until its variant is
    reported, its handle is armed again or the session ends. An arrival goes to an arming it matches,
    the one whose match passed the most plan actions first, then the first armed, which is today's
    mock server's best score measured on the plan rather than on HTTP's fields. One that matches
    none fails the arming it came closest to. Every exchange of a variant is merged into its
    evidence, failed if any failed. `engine/kernel/tests/several_armed.rs` holds each decision on
    the real HTTP transport.
  - The facade's `executeTest` adds every interaction pact-js would serve to one session and arms
    them all: `PactV3`'s, and `Pact`'s added since its last `executeTest`. Its failure names each
    interaction's missing request or mismatches. `test/consumer-facade.test.ts` runs two
    interactions in one test, one interaction called three times, and a test that never calls one,
    which fails naming it and writes no contract.
  - The engine-protocol spec's `serve-variant` and the variant-semantics spec's §4.1 and §4.2 say how
    long an arming lasts and what several exchanges of a variant mean, and the migration note's row
    for several interactions is `kept`.
  - Not foreseen: nothing in the kernel's own tests, the conformance suite or either SDK depended
    on the first request ending an arming. A Janus DSL test that calls its mock twice under one
    variant is now served twice.

- **S2.14 Message interactions in the SDKs** — **M**, split from S2.12 by ADR 0067 decision 6. The
  engine hands a message to the host, and neither SDK can build one: their DSL is HTTP's. A message
  builder (description, states, metadata, body, and a synchronous message's request) and an `execute`
  that, for a message, starts no transport and hands the closure the message, its body as octets with
  its type, in place of a mock, then reports the closure's verdict as for any variant. Specified in the
  behavioural spec first, with conformance cases, and built in both SDKs. S2.5b's and S2.5c's message
  calls build on it.
  *Exit:* a TypeScript and a JVM consumer test each record an asynchronous and a synchronous message
  interaction, and `janus verify` verifies the contract through a message producer.
  *Done 2026-11-04*, as [ADR 0068](decisions/0068-build-a-message-with-its-own-builder-and-hand-the-closure-the-message-in-place-of-a-mock.md) decides:
  - The behavioural spec has `message`, `message-contents` and `message-request`, and `execute` a
    message form: no `start-transport`, and the closure handed `(message, variant)`. A message's body
    always declares its type, `content`'s or `application/json`, since no transport says what an
    undeclared one is. Both SDKs build it (`MessageBuilder` and `ReceivedMessage` in TypeScript;
    `MessageInteraction`, `MessageSlots`, `ReceivedMessage` and `MessageTest` on the JVM, with
    `JanusExtension.variants` for a message), and both drivers replay message chains.
  - Nine conformance ids, with four translation cases, three scripted cases and `live/message-contract`,
    whose content is the engine's record of an asynchronous message with an `optional` member and a
    synchronous one. Both SDKs pass all 81 cases, and the live contracts are byte-identical across them.
  - `test/messages.test.ts` and `MessagesTest` record an asynchronous, a synchronous and a text message,
    and a `Verifier`'s message producers verify the contract, each producing the variant a
    `whenVariant` state parameter names.
  - The idiomatic layers' budgets rose by what the builders cost: TypeScript from 860 to 980 code lines,
    the JVM from 2,100 to 2,300.
  - Not foreseen: a producer is asked for a message with its description and states, never its
    variant, so a contract's message variants are told apart by a `whenVariant` parameter, as an HTTP
    interaction's are. The tests do that; nothing else needed it.
  - Left out: a message naming its transport kind (ADR 0068, until S6.2 gives one a meaning).
- **S2.15 A served example's octets, as octets** — **S**, found building S2.5c. A generated payload
  is a JSON document per slot, so an example that is octets (`encoded: base64`, a body no component
  decodes) is served as its base64 text: a converted interaction keeps the generated value where its
  example decodes to bytes. pact-js's `withContent(contentType, buffer)`, `withBinaryContent`,
  `binaryFile` and `body` replies reach the test that way, and so does any binary body a contract's
  message records. The payload carries bytes where a shape's example is bytes, `wire_parts` and the
  mock encode them as `base64`, and a fresh generator's value is filled around them.
  *Exit:* a facade test given octets, as an HTTP reply and as a message, is handed exactly those
  octets, and the `it.fails` in `test/examples/messages.test.ts` becomes an `it`.
  *Done 2026-11-05*, with no new ADR: the shape language and contract-file spec §5.3 already had
  octets, and only the generator dropped them.
  - A payload's slot is a document or octets (`variant::generate::Generated`). A slot whose shape
    resolves to an example tagged `base64` is octets, through `nullable`, `one-of` and `any-of`. Inside
    a document such an example is still its base64 text, since JSON has no bytes.
  - `wire_parts`, the mock's reply and the recorded variant tag octets `base64`, with the slot's
    declared type, and no content component encodes them. A generator fills the rest of the payload
    and leaves octets alone, since its value is a document.
  - A converted interaction's example is served as the mock serves it (`wire::served_slot`): octets
    no component claims are served as those octets, whether `upgrade` recorded them as `base64` or,
    being UTF-8, as `text`. `decode_slot` is unchanged, so no verdict moves.
  - `tests/pact_interactions.rs` gives a facade message and an HTTP reply octets that are not UTF-8
    and checks they are served exactly, and the message's contract records them. The facade's binary
    message test is an `it`, and `test/consumer-facade.test.ts` has the HTTP reply's.
    [`consumer-test-migration.md`](consumer-test-migration.md)'s binary message row is `kept`.

**Done when** both SDKs pass the extended conformance suite against a pinned engine, the consumer
example suites of pact-js and pact-jvm run on the compatibility facade (pact-jvm's JUnit 4 ones,
S2.5b, those S2.5d holds, and pact-js's plugin one, S2.5a, excepted), both SDKs have graduated (S2.9), and early
adopters publish contracts to a broker that the stage 1 verifier checks. S2.7 lands when §7.1 answers,
before or after.

### Stage 3: Shapes and variants in the DSLs — **L**

The RFC's answer to optional fields, delivered to users.

- **S3.1 The DSL decisions, first** (gate D) — **S**: whether an array admits `[]` by default
  (finding 2); how to exclude combinations a provider cannot produce (finding 35); how correlated
  fields are written, `oneOf` or independent members. Each is an ADR before S3.2 starts.
  *Done 2026-11-11* (ADRs [0079](decisions/0079-keep-each-likes-minimum-at-one-and-exercise-a-list-that-may-be-empty-with-an-element-first.md),
  [0080](decisions/0080-write-an-exclusion-on-the-interaction-as-its-own-sampling-policy.md) and
  [0081](decisions/0081-write-a-correlation-the-consumer-relies-on-as-a-one-of-and-split-a-provider-object-by-its-discriminator.md)):
  - `eachLike`'s `min` stays 1, and the DSL has one array operator: `{ min: 0 }` says a list may be
    empty. A default of 0 would add no variants, but the base variant would serve `[]` for every list.
    `janus upgrade` writes a bare v1–v4 `type` on an array as `min: 0`, as v1–v4 read it, so pact-jvm's
    `eachLike` keeps its meaning through the facade. Its `rule-narrowed` finding is gone, and
    `corpora/legacy/upgrade-array-any-length/` holds both paths to `[]`.
  - A list that may be empty is exercised with an element first. Its default point is `min+1`, and its
    interior is gated by every point with an element, gates on one dimension being alternatives. The
    empty variant assigns nothing inside the list, so no pair is counted for it. Before, four of seven
    variants of such a list served `[]`, and two pairs were counted for them alone. That replaces variant
    semantics §3.3's vacuous-coverage rule, which no engine implemented. Selections of spaces with no
    `min: 0` list do not change.
  - An interaction specification has a `policy` member, §3.8's third layer. The engine validates it and
    resolves its references at `add-interaction`, applies it at `variants`, and the contract records it
    with full ids. An exclusion is reported with its reason under `exhaustive` too, which it was not.
    S3.2's `exclude` writes it.
  - A correlation the consumer relies on is a `oneOf`, and an exclusion is for a combination it handles
    that the provider cannot produce. The subsumption walk splits a provider object whose discriminator
    is an `equality` or an `any-of` by the consumer's alternatives, where it answered `unknown`.
- **S3.2 The native DSL** — **L**: `optional`, `anyOf`, `oneOf`, `eachLike`, `forbidden`,
  `whenVariant`, `variantCases` and `exclude` (ADR 0080), designed with the community, specified first, then implemented in
  both SDKs under the conformance suite.
  *Built 2026-11-11; the community review is open*:
  - The prototype's DSL already had every primitive but `exclude`, each specified and held to
    conformance cases. `exclude(when, reason)` is on both SDKs' interaction and message builders, in
    the behavioural specification, and covered by four cases. It writes the interaction's
    `policy.exclude` and checks nothing, the engine resolving its references when the interaction is
    added.
  - `exclude` is the only member of the sampling policy the DSL spells, on an interaction or for a
    suite. Pins, strategy, budget and boundaries can be added later as a minor change, and none could
    be removed once frozen. A host still passes a policy on each `variants` call.
  - [`native-dsl-review.md`](native-dsl-review.md) is the surface put to the community: every
    primitive in both spellings, what is decided, and six open questions, each with its current
    answer. The surface freezes, as stage 3's exit requires, when the review's answers are in the
    specification.
- **S3.3 `http:media-type` and list-valued headers** (finding 1) — **M**, as namespaced operators the
  HTTP component contributes, so a consumer's `application/json` accepts `; charset=utf-8` again. The
  media-type half moved to S2.16, brought forward by S2.5b; list-valued headers are this item.
  List-valued headers stay here rather than in stage 1a, deliberately, though S1.1's ledger carries a
  disagreement they account for (a repeated response header judged as one list). Treating header
  values as lists has broken users more than once across the Pact implementations, in issues and
  pull requests. The trouble is HTTP/1.x's comma-joined values, which only some headers define as
  lists; HTTP/2 and later carry each field line separately and define field values precisely. So the
  semantics are specified per HTTP version, and checked against those reports, before they change.
  *Done 2026-11-11* ([ADR 0082](decisions/0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md)):
  - The reports were pact-jvm's and pact-reference's header history since 2019. They split every header
    on commas, then exempted single-value names, then (2025–2026) split only twelve known list names,
    and pact-jvm fixed a regex on `Accept`'s whole value last week. Each fix let the matcher guess, from
    a header's name, what the author meant. So no header is a list because of its name: the contract
    says so.
  - The HTTP transport presents a header as its field lines, never split, in every version. HTTP/2 and
    HTTP/3 `Cookie` crumbs are joined with `"; "`, as RFC 9113 §8.2.3 and RFC 9114 §4.2.1 require
    (component-interfaces spec §5.9).
  - The HTTP component contributes `http:list`, whose `elements` are a list's elements in order. It
    admits a header whose field lines, joined with commas and split outside quoted strings, are those
    elements, so `a, b`, `a,b` and two field lines all match. Both SDKs spell it `headerList(...)`,
    accepted only as a header's value; a plain list keeps meaning field lines, which `Set-Cookie`
    needs. Three conformance ids cover it, and the review note asks about it as a seventh question.
  - `janus upgrade` writes `http:list` for a header v1–v4 compare as a list with no rule: one
    `pact_models` split, or a value with a comma. Its `rule-narrowed` judgement is left only for a value
    with parameters. A header's rule applies to each of its values, in the legacy compiler (a
    `flow:for-each` over values split as today's verifier splits them) and in the upgrade (an
    `each-like` of the rule, at least one). S1.1's repeated-header entries are gone, and
    `headers/list-values` is a new fixture both paths pass.
  - Not foreseen: the engine wrote a component operator's node as it arrived, so two SDKs building
    `http:list` in different orders wrote different contracts. A component node's members are now
    written by name, their values as they arrived, which reorders an existing `http:media-type` node
    the next time its contract is written. An upgraded contract with a header rule also gains that
    `each-like`'s cardinality dimension in its recorded space, though it still runs base-only.
- **S3.4 `upgrade` without the media-type narrowing** — **S**. It already reports the narrowing; with
  S3.3 it stops making it. Moved to S2.16, with S3.3's media-type half.
  *Done 2026-11-11*, for what S2.16 left ([ADR 0083](decisions/0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md)):
  - S2.16 made `Content-Type` a media type, and v1–v4 read `Accept` as one too: `janus upgrade` still
    wrote it as `equality`, failing a quality or a charset in another case its pact passes. It writes an
    `Accept` of one media type as `http:media-type` now.
  - Not foreseen: today's verifier reads parameters in those two headers only, and compares `Accept`
    element by element. The legacy compiler read them in every header, and compared an `Accept` list
    as one value, so `janus verify` of a pact disagreed with it both ways. `Accept` and `Content-Type`
    compile to `legacy:header-value`, now element by element, and every other header to a new
    `legacy:header-text`, a parameter compared as text.
  - So ADR 0082's parameters judgement was given where nothing was narrowed. It is left only on an
    `Accept` of several elements, `http:list`, which compares each exactly.
  - S1.1's fixtures `headers/parameters` and `headers/parameters-exact` pin it against today's
    verifier; the upgrade ledger has the one judgement's entries. Three legacy corpus cases pin the
    plans, and `upgrade_agreement.rs` lists the judgement's case.
- **S3.5 Variant failure reporting in each test framework** — **M**: one test per variant where the
  framework registers tests dynamically, a per-variant result list where it does not, and the exchange
  loop's match decision as an event a host can surface while the run is going (variant ergonomics
  report, recommendations 1–3).
  *Done 2026-11-11* ([ADR 0084](decisions/0084-tell-what-the-mock-made-of-each-request-while-the-test-runs-and-make-each-variant-a-test-where-the-framework-can.md)):
  - Recommendation 2 was already `execute`: every variant runs, and its one failure names each failed
    variant with the engine's mismatches (ADR 0064).
  - One test per variant: JUnit 5 had it. Spock's `where:` block takes `janus.variants(interaction)`
    and its body `janus.run(variant) { mock, v -> }`. Vitest and Jest as ES modules take
    `await janus.variants(interaction, closure)` at a file's top level. Jest from CommonJS cannot
    register a test after an `await`, and keeps `execute`. `framework/test-per-variant` runs all four.
  - The match decision is an event: `consumer-session/create` takes `events: true` and answers with a
    stream of `consumer-session/exchange` events, one per request, which `finalise` ends without
    waiting on the host. Both SDKs drain it while each closure runs, without holding the engine, and
    log each, a rejected request at warn, naming the interaction and the variant
    (`live/exchange-events-logged`). The engine then says it only at debug.
  - Not foreseen: Groovy cannot choose between two `run` overloads that differ only in the closure's
    interface, so a message's rows are a `MessageVariantRun` of their own. And a stream whose host
    stops draining blocks its producer, which `finalise` would have deadlocked on, so it closes the
    stream rather than append to it.
- **S3.6 Generators in the DSL** — **S**. Split from S1.19 on 2026-10-25. A shape carries a generator
  and a mock fills it fresh on every exchange (ADR 0048), but no DSL can attach one, so a consumer
  suite writes no generated value unless it hands the engine an interaction specification. A DSL
  primitive naming a generator and its configuration, specified in the behavioural specification
  first and implemented in both SDKs. The SDK specification refuses `like(v)` with a random function,
  on ADR 0008's grounds. A declared generator does not run into that refusal: the engine generates the
  value and the recording stays the example.
  *Exit:* the consumer conformance case for a served generated value that S1.19's exit named, passing
  in both SDKs.
  *Done 2026-11-12* ([ADR 0085](decisions/0085-name-a-generator-in-the-dsl-on-the-value-it-produces-and-refuse-one-nothing-provides-when-the-interaction-is-added.md)):
  - `generated(of, generator, config?)` is the primitive, in the behavioural specification and both
    SDKs: the node `of` compiles to, with `generator: { name, config }`. It is not a node of its own, so
    it goes wherever its value may: a path, a header, a body's member, a message's metadata. The
    generator's name is its component's, `pact:Uuid`; the DSL has no helper per generator, and the
    review note asks whether it should, as an eighth question.
  - It wraps one value, a plain scalar or a value helper. A node whose value the running variant
    chooses (`anyOf`, `optional`, `eachLike`, ...) is refused at the call, since the generator would
    serve its own value for every variant; `optional(generated(...))` is the spelling.
  - `live/generated-served-fresh` is the exit's case: the mock serves the generator's value and the
    contract records the example, in both SDKs, byte for byte. Four more cases cover the node and the
    refusals, and live cases can now say what a mock served (`expect-body`).
  - Not foreseen: the engine asked a generator only when it produced a value, so a misspelt
    `pact:Uiud` was a log line on every exchange and the example was served in silence. `add-interaction`
    now asks each generator once and refuses one nothing provides, or configured as its component
    cannot use, as `interaction-invalid` at the node's `generator`. And ADR 0048's walk did not go into
    a `one-of`, which no upgraded pact has and the native DSL does: it now fills the alternative whose
    discriminator the value binds.
  - The behavioural specification's `produces` gains a `shape-member` kind, for a primitive that writes
    a member on a node it is given.
**Done when** the RFC's consumer example runs natively in both SDKs, the demo runs on them, and the DSL
is frozen as the major version's surface.

*Where the exit stands, 2026-11-12*: the first two hold, and the freeze waits on the review.
- The RFC's consumer example runs in both SDKs against the real engine:
  `sdks/typescript/test/rfc-example.test.ts`, the JVM SDK's `OrderConsumerTest` and `EndToEndTest`, and
  `conformance/cases/translation/rfc-order-body.json` for both.
- The demo stays TypeScript, since its consumer is a web app. The JVM SDK's run of the same loop is
  `OrderConsumerTest`. `demo/run.sh` now installs the SDK as a project does, from the tarball `npm pack`
  builds from the tree (the file a release publishes), not through an alias to its source. Its consumer
  declares `shippedAt` and excludes the one combination the sample provider cannot produce, which it left
  out before because the DSL had no `exclude`. `demo.gif` is recorded again.
- The DSL is frozen when [`native-dsl-review.md`](native-dsl-review.md)'s answers are in.

### Stage 4: Provider shapes and the subsumption check — **L**

The part of the RFC no Pact user has today: catching what the provider may send that no consumer tested.

Reviewed 2026-11-12, before it started, against what stages 1–3 built. The engine already has the walk,
the provider-shape document, recording (`provider-shape-session/*`, engine-protocol spec §8.5), policy
and `janus check` (tasks 7.1–7.4). What it lacks is a way for a real provider to produce a shape, and a
walk that can decide the operators stages 1–3 added. The review gave every item an exit, added S4.7, and
found that recording cannot be used as specified (S4.1). S4.1's ADR and S4.7 come first. S4.3 starts
once there are shapes to publish.

- **S4.1 Recording provider shapes from provider test suites** — **M**, in each provider language's
  test framework, through the S1.15 integrations. The engine records a shape, and nothing but
  `engine/kernel/tests/provider_shape_record.rs` calls it. Three things stop a real suite using it, and
  an ADR decides them first:
  - *Identity.* `observe` names the interaction by the consumer's description and state names, which a
    provider's own tests do not know. Spike 7.3 §2 found this blocks `recorded` as it blocks `derived`.
    An observation should carry the request it answered, so the recorder can write a `selector`
    (ADR 0025) instead. A request's literal path selects only itself, so the operation's template has
    to come from somewhere: the test names it, or the integration reads it from the framework's routing.
  - *Octets.* `observe` takes decoded values, so an SDK would have to decode a JSON, XML or form body
    itself, which principle 4 forbids. It should take each slot's octets and type, as a transport's
    parts are, and decode them through the session's content registry.
  - *Which route first.* A verification run knows each contract's descriptions, so recording what the
    provider answered during `janus verify` (`observed`, design 2.8 §2.3) needs no selector, but sees
    only what consumers asked for. The ADR decides whether it comes first, beside recording from the
    provider's own tests, or not at all.
  [ADR 0086](decisions/0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md)
  decided them on 2026-11-12. Each observation names its operation with the DSL (`http:path`'s
  `pathTemplate`), is read as an arrival through the transport and content components, and is kept apart
  by the transport's `outcome-slots` (HTTP's `status`). The engine's host writes and merges the shape,
  with the recorder's counts kept per test file in the build directory. Recording during verification is
  S6.8, and reading a framework's own responses and routes is S6.7.
  *Exit:* in each SDK, a provider test suite whose tests never name a consumer's interaction records a
  shape, and `janus check` matches it to the demo's contract by selector and finds the `CANCELLED`
  status M5 found.
  *Done 2026-11-12* (ADR 0086):
  - `provider-shape-session/observe` takes `operation`, the entry's selector, and the transport's own
    parts, a body's octets decoded by the engine; the HTTP component runs `http:path`, and selectors
    run with the engine's matchers. `finalise`'s `write` has the engine's host write the shape from
    every source's counts. Both SDKs have a `ShapeRecorder` and `pathTemplate`, and seven conformance
    cases cover them. `live/recorded-shape` pins the shape both write from the sample provider's
    answers, and `engine/kernel/tests/provider_shape_by_operation.rs` checks it against the sample
    provider's pact, the pair the demo uses: matched by operation, it finds `CANCELLED`. The demo's own
    contract is written when the demo runs, so the sample provider's checked-in shape is now recorded by
    operation too (`samples/order-service/shapes/`, which that test regenerates with
    `SHAPES=overwrite`), and `demo/run.sh --ci` checks the contract it records against it, matched by
    operation, finding `CANCELLED` and the empty list.
  - Not foreseen: nothing kept one operation's outcomes apart, so a 404 recorded beside the 200s made
    every member of the order optional. A transport now declares `outcome-slots` (component-interfaces
    spec §5.10), HTTP's the status, which the recorder writes into the selector; and an entry naming
    the interaction's states is used over one naming none (design 2.8 §2.2).
  - `finalise` answers the shape beside `written`, since the schema check refuses dropping a required
    member. The frame schema did not name the recording operations. Vitest puts no `expect` on the
    global object, so the TypeScript SDK's default source comes from `useShapeRecorder` in its Jest and
    Vitest integrations; the JVM SDK's is the class that made the recorder.
  - A recorded `Content-Type` against an upgraded pact's `http:media-type` is a review, as the review of
    stage 4 predicted: S4.7.
  - Budgets: the TypeScript idiomatic layer moved from 1,200 to 1,350 lines and the JVM's from 2,700 to
    2,900, each for its recorder.
- **S4.2 Deriving shapes from OpenAPI and protobuf** — **M**, emitting selectors so they match
  consumer interactions by operation (ADR 0025). Spike 7.3's findings are the specification. Its
  importer and corpus were deleted with the rest of the spike code (S0.12) and are at `b8d5010`. The
  spike recommended two things this item adopts unless an ADR says otherwise: the importer is a tool that
  writes the document, outside the engine and the component model (§5, option c), and an array with no
  `minItems` makes no cardinality claim (§4.2). An undiscriminated `oneOf` or `anyOf` becomes `any`, and
  the importer reports each mapping that loses something, since a silent widening is how a derived shape
  misleads. A protobuf shape is useful only to a contract with a protobuf body, which S5.12 makes
  possible, so the protobuf half may land after it.
  *Exit:* spike 7.3's hand-authored OpenAPI document imports into a shape that `janus check` matches by
  selector and that reproduces the recorded shape's findings, and the generator-emitted one's lossy
  mappings are each reported.
  *Done 2026-11-13* (ADR 0088):
  - `janus derive <document>` reads OpenAPI 3.0 and 3.1, as JSON or YAML, and writes a `derived`
    shape: one entry per operation and documented status, selected by method, `http:path` template
    (the `servers` path in front, or `--base-path`) and status, a range less the statuses documented
    explicitly so no two entries tie, and no `default`. Each entry has the response's documented headers
    (as field lines, a header's schema read as text), its `Content-Type` as `http:media-type`, and its
    JSON body. Every mapping that loses something is reported by code and JSON pointer. The command
    speaks no protocol, as `component` does not.
  - The sample provider has its OpenAPI document, `samples/order-service/openapi.yaml`, spike 7.3's
    hand-authored one. `cli/tests/derive.rs` derives it, and against the sample provider's pact the
    derived shape matches both interactions by selector and finds every finding the recorded shape
    finds, and two more: any `id`, where the recorder saw one, and a review of `date-time` against the
    pact's regex. The generator-emitted document's two lossy mappings are each reported, and every
    derived shape parses with the kernel's own reader. The trycmd cases `derive*.toml` pin the output,
    `derive-every-mapping` with one operation per construct.
  - Not as the plan said: an array with no `minItems` is `min: 0`, reported as `cardinality-unstated`,
    not "no claim". The shape language can write no claim only as `min: 1`, which hides the empty list
    the sample provider really answers; `--assume-non-empty` writes that instead.
  - Not foreseen: a header's schema describes the text of a field line, so an `integer` header is a
    `regex` of digits and a `boolean` one `'true' | 'false'`, or no recorded or consumer value would be
    admitted.
  - The protobuf half is S5.12's (ADR 0088 decision 8; moved from S5.2 by ADR 0106, since a plugin
    cannot decode), done with it: `janus derive` reads a `.proto` (ADR 0123).
- **S4.3 The broker PR series** (broker notes §10, rows 1–8) — **XL**, as S4.3a–f: a resource for
  provider shapes, decisions computed on read, subsumption reasons in `can-i-deploy`, stored policy, and
  rendering from the report's own words. On this side, `janus publish` learns provider shapes (S1.3)
  and `janus check` publishes its report (row 6). The rows are pull requests to the Pact Broker, whose
  maintainers decide them (§7.5). PactFlow's side is PactFlow's to decide.
  Reviewed 2026-11-15, before it started, and extended to two brokers: the Ruby Pact Broker
  (`pact-foundation/pact_broker`) and its Rust port (`YOU54F/pact_broker-rs`). The series targets
  today's broker and its data model; the broker redesign is a separate thought experiment, and nothing
  here waits on it. The review found five things the broker notes do not say:
  - *Each row is a pair.* The Rust port holds itself to the Ruby broker's answers: Ruby is its source
    of truth, its tests run both brokers alternately on one database, and one OpenAPI document and
    drift suite is run against both. So a row is one change made twice, with one migration (Ruby's
    `db/migrations` and the port's `migrations/postgres` and `migrations/sqlite`, any new column
    nullable or defaulted) and one set of OpenAPI operations, never a Ruby series ported afterwards.
  - *The series lands behind a feature switch.* Both brokers already have one mechanism:
    `PACT_BROKER_FEATURES`, read by `PactBroker.feature_enabled?` in Ruby and by the port's `features`
    setting. Every row but row 1 is behind a `janus` feature there, set by environment variable or
    configuration value, so a pair can merge before the series is whole and neither broker answers
    differently from the other with it off. The port may also put the engine embedding behind a Cargo
    feature, so a build without it carries no WASM runtime. With the feature off, no new route is
    served, no new link is advertised and no new event name is accepted; the migrations run either way.
  - *Rows 7 and 8 need the engine.* The notes say nothing before row 9 does. But a decision applies
    exemptions, their expiry and their provenance (ADR 0016, ADR 0089), which is `subsumption/decide`,
    and a broker that applied them itself would be the second implementation notes §3a and §6 reject.
    So the embedding is proven first (S4.3a) and rows 7 and 8 decide through it. S4.5 keeps what is
    left of row 9: recomputing the *walk* on a cache miss.
  - *Row 1 is written.* pact_broker#1045 was approved and closed unmerged, only because a pull request
    from a fork cannot pass that repository's required checks. It was opened again from `origin`'s
    branch as pact_broker#1093 and merged on 2026-11-15 (`6298abd2`). The port has the same fault
    (`src/api/resources/can_i_deploy_path/mod.rs`, whose badge takes a `bool`).
  - *The notes' citations are of `fd6e5b63`.* Ruby's `master` is 124 commits on; of the cited sites
    only `pacts/generate_sha.rb` and `api.rb` changed. The port was last reconciled to v2.124.0, and
    S1.3's harness pins 2.121.2. Nothing here has run against the port: the one contact is
    pact_broker-rs#11.

  The rows and their sites, the port's under `src/api/resources/` unless they say otherwise:

  | Row | Change | Ruby (`lib/pact_broker/`) | pact_broker-rs |
  |---|---|---|---|
  | 1 | an unknown `can-i-deploy` badge is grey | `badges/service.rb` | `can_i_deploy_path/mod.rs` |
  | 2 | `specification: "janus"` is stored | `api/contracts/publish_contracts_contract_contract.rb`, `contracts/contract_to_publish.rb`, `contracts/service.rb` | `pacts/contracts.rs` |
  | 3 | Janus-aware content extraction and SHA | `pacts/content.rb`, `pacts/generate_sha.rb`, `pacts/sort_content.rb` | `src/services/pact_content.rs`, `metrics.rs` |
  | 4 | the provider-shape resource and its table | the version routes in `api.rb`, a migration | `pacticipants/versions.rs`, an entity, a migration |
  | 5 | `provider_shape_changed` | `webhooks/webhook_event.rb` | `webhooks/mod.rs`, `webhook_templates.rs` |
  | 6 | stored subsumption reports | a table keyed (contract SHA, shape SHA, engine version) | the same migration |
  | 7 | subsumption reasons in the decision | `matrix/reason.rb`, `matrix/deployment_status_summary.rb`, `api/resources/can_i_deploy.rb` | `matrix_reasons.rs`, `can_i_deploy.rs` |
  | 8 | stored policy, and the exemptions page | `integrations/` | `integrations.rs`, the UI templates |

  - **S4.3a Groundwork** — **S**. Four things the rest stands on:
    - The broker notes are a record, so their §10 is checked again against Ruby's `master` and each
      site mapped to the port's, in a new document beside this plan that the pull requests cite.
    - A baseline: S1.3's broker checks (the recorded scenario, the client's own pact, the differential
      harness's broker cases) run against the port as they do against the pinned Ruby broker, and what
      differs is reported to the port, not worked around here.
    - The embedding: `janus-engine.wasm` answers `subsumption/decide` under Ruby's `wasmtime` gem,
      the one claim the notes took on report, and under the `wasmtime` crate in the port. An ADR
      records the result, and what a broker does when the artifact is absent.
    - The `janus` feature, in both brokers, with a test in each that the feature off changes nothing a
      client sees. It lands with the first pair that needs it.
    *Exit:* the site map; the baseline's differences each an issue on the port or an entry in the
    ledger; `decide` answered from both brokers' languages; and the maintainers of both have seen the
    series' outline (§7.5).
    *Done 2026-11-15* (ADR 0092). The outline (`broker-pr-series.md` §6) was posted to the Pact
    maintainers' Slack channel the same day.
    - The site map is [`broker-pr-series.md`](broker-pr-series.md), checked against Ruby's `9b6a3a62`
      and the port's `cd5fa88`, with each row's sites in both, what moved since the notes, the
      `janus` feature, the baseline, and the outline for the maintainers (its §6).
    - The embedding: `janus-engine.wasm` answers `subsumption/check` and `subsumption/decide` under
      Ruby's `wasmtime` gem 50.0.0 (`engine/wasm/hosts/ruby/pipe.rb`) and under the `wasmtime` crate,
      granted nothing. `engine/component-host/tests/engine_wasm.rs` runs one conversation (the sample
      provider's pact against its recorded shape, decided under no policy, then under an exemption
      the day before and the day after it lapses) through the native engine and the artifact under
      both runtimes, frame for frame. CI's Linux job and the release workflow run the Ruby half.
      ADR 0092 decides that a broker hosts the artifact pinned by digest, one instance per decision,
      and refuses to start with the feature on and no usable artifact.
    - Not foreseen: the artifact could not decide a shape selected by operation. It registered no HTTP
      component, so `http:path` matched nothing, and it answered `not-checked` where `janus check`
      found three findings. `pact_janus_component_http`'s transport is now behind a default
      `transport` feature, and the WASM engine registers its matchers.
    - The baseline: against the port, the differential harness's broker cases find no difference
      (1,383 verdicts, the ledger's 13 and nothing else), and the client's own pact verifies. The
      recorded scenario concludes the same at every step, and four responses differ:
      `X-Pact-Broker-Version` is missing, a pact fetched by its `metadata` link has no
      `pb:consumer-versions`, a pacticipant created by publishing has no generated `displayName`, and
      a changed-content notice diffs the compact JSON. The last is on the port's own backlog. The
      other three are pact_broker-rs#20, #21 and #22. The
      harness's `--any-version` now accepts a broker that does not state its version.
    - Not as the plan said: more of the cited sites moved than `generate_sha.rb` and `api.rb`.
      `pacts/repository.rb` gained interaction flags, and the HTML renderer (row 10) was rewritten.
      `IgnoredReason`, the notes' precedent for an exempted finding, has been dead code since 2021,
      and the port has no counterpart, so row 7 builds it again. Ruby's `feature_enabled?` turns every
      feature on outside production, so the series checks `janus` with `ignore_env`, as the port's
      switch already behaves. The Ruby broker supports Ruby 3.2, and the gem's precompiled builds need
      3.3.
    - The `janus` feature lands with row 2, as planned. Row 10, which the plan left unnumbered, is
      S6.10.
  - **S4.3b The Janus side** — **M**, an ADR extending ADR 0032 first. `janus publish` takes a provider
    shape. `janus check --broker-url` fetches the provider's shape by version or by branch, so a
    consumer's pipeline wires no pair by hand, and publishes its report. Each is a protocol operation
    behind the `broker` capability, never the CLI speaking the broker's API. The client finds each
    capability by the HAL link the broker advertises, as it finds publishing today, and sends
    `specification: "janus"` only where the broker says it stores one: gate B's default does not move.
    The client's own pact with the broker gains these interactions, and the port verifies that pact as
    it verifies its others.
    *Exit:* the operations are in the engine-protocol spec with schemas and examples, and the client's
    tests pass against a broker built from S4.3d.
    *Built 2026-11-18* ([ADR 0093](decisions/0093-publish-and-fetch-provider-shapes-and-reports-through-the-engines-broker-client-found-by-the-links-a-broker-advertises.md)).
    Its exit's first half is met, and its second waits on S4.3d:
    - `broker/publish-provider-shape` and `broker/check-contracts` are in engine-protocol spec §8.7,
      with schemas and a worked example (`examples/broker-shapes.md`). `check-contracts` fetches each
      provider's shape once, checks each pair, and, when asked, publishes each report to the link
      the shape's own document gives, with the contract it is about. It returns reports and does
      not decide: `janus check` asks `subsumption/decide`, as it does over files. A provider with no
      shape there is `not-published`, replay-only. A broker that stores no shapes fails by name.
    - The broker half the client expects is ADR 0093 decision 3, and
      [`broker-pr-series.md`](broker-pr-series.md) §8 sets it out for S4.3d: `pb:publish-provider-shape`,
      `pb:provider-shape` and `pb:latest-branch-provider-shape` on the index, and a shape's
      `pb:publish-subsumption-report`. `pb:publish-janus-contracts` answers §7's open question.
      With it, a Janus contract is sent as `janus`, and without it as `pact`, so no deployed
      broker sees a change.
    - `janus publish` publishes shapes beside contracts, a shape for `--provider-app-version`.
      `janus check --broker-url` takes `--provider-version` or `--provider-branch`, and `--publish`.
    - The client's pact with the broker has a second file, the `janus` feature's, verified when
      `JANUS_PACT_BROKER_JANUS` names a broker with the feature on. Until one exists, the client and
      the CLI are tested against `tools/test-servers`' `BrokerStandIn`, which serves what the ADR
      says.
    - Not foreseen: `broker/publish-contracts` published a contract sent as its text (ADR 0063) as
      a JSON string. It now publishes the document the text holds.
  - **S4.3c Rows 1–3** — **S**. Row 1 is merged in both brokers: Ruby's half is pact_broker#1093
    (`6298abd2`, 2026-11-15) and the port's is pact_broker-rs#23 (`2f5a25b3`, 2026-11-28). Rows 2 and 3
    make a Janus contract a stored pact version under its own word, with a content
    SHA that reads its interactions. They are one pull request in each broker, pact_broker#1094 and
    pact_broker-rs#24, opened 2026-11-16, whose decisions are [`broker-pr-series.md`](broker-pr-series.md) §7: a
    contract is recognised by its `$format`, its SHA is the one it gets as a pact today, and the
    `janus` feature lands with them.
    *Exit:* with the feature on, a contract published as `specification: "janus"` is stored, deduped
    and diffed by both brokers, and fires `contract_content_changed` when and only when its
    interactions change; with it off, both refuse it as they do today.
  - **S4.3d Rows 4–6** — **L**. The shape is stored verbatim against a provider version, with its
    content SHA and its provenance, never merged across versions (notes §2). `provider_shape_changed`
    fires when the SHA differs from the previous version's. A report is stored as published, a cache
    and never a decision (notes §4).
    *Exit:* in both brokers, a provider publishes a shape and reads it back by version and by branch,
    the event fires once for a change and not for a republish, and a report `janus check` published is
    read back by its pair.
  - **S4.3e Rows 7–8** — **L**. `can-i-deploy` gives subsumption reasons, computed on read from the
    stored report, the policy's layers and today's date through the embedded `decide`; the reasons take
    the severities notes §5 gives them, an exempted finding kept and marked as `IgnoredReason` keeps
    one. Policy is a resource on the integration, one more layer and passed unmerged, with the
    exemptions page, and the pair view renders the report's own text (notes §7).
    A report the broker does not hold is computed when a decision needs it, for that pair, within a
    time budget, and stored (ADR 0095).
    *Exit:* both brokers give the same decision and reasons `janus check` gives for the same documents,
    policy and date, including an exemption that lapsed with no document changing, and a pair whose
    report no CI run published.
  - **S4.3f The demonstration** — **M**. `demo/run.sh` takes a broker, and CI runs it against a Ruby
    broker and the port, each built from the series with the feature on. It includes a message-only
    provider (S4.6).
    *Exit:* S4.3's, below.

  *Exit:* the demo's loop runs against each broker built from the series, and `can-i-deploy` gives a
  subsumption reason. Whether the series merges is the community's, and the stage's exit waits on it as
  stage 1a's waits on pilots.
- **S4.4 Policy** — **S**: a `provenance` selector on policies and their exemptions (finding 9B). Spike
  7.3 §6 found it is the only axis on which a derived shape's noise separates from its signal, so a team
  can block on `recorded` findings and warn on `derived` ones. Whether `block` ever becomes a default is
  gate P, judged on pilot data, not decided now.
  *Exit:* design 2.8 §7 has the selector, and a `janus check` test gives a `recorded` finding and a
  `derived` one each the severity its policy names.
  *Done 2026-11-13* (ADR 0089):
  - A subsumption report records each matched interaction's `provenance`. A policy's `provenance` names
    actions per provenance, which beat `on-finding` and `on-review` whatever layer set those, so
    `janus check --on-finding block` over a policy that warns on derived findings blocks all but them.
    An exemption may select by `provenance`. The compatibility report echoes the map, gives each finding
    entry its provenance, and splits a pair's `subsumption-findings` and `subsumption-reviews` reasons
    by action, naming the provenances when the policy names any. Design 2.8 §6.1 and §7, and
    engine-protocol spec §8.6's reason table, say so; the three schemas carry it, and the SDKs'
    bindings were regenerated.
  - `cli/tests/derive.rs` is the exit: one `janus check` run over the sample provider's pact against its
    recorded shape, and the same pact under a second name against its derived one, with a policy that
    warns on derived findings and `--on-finding block`, blocks the first pair and warns on the second.
    `engine/kernel/tests/compatibility.rs` covers the layering, a pair whose shape mixes provenances,
    and the exemption selector.
  - `janus check`'s flags keep their one form; a provenance form waits until someone asks (ADR 0089
    decision 6). No default changed: gate P.
- **S4.5 The WASM offline artifact in the broker** (broker notes row 9) — **M**: recompute on cache
  miss, in both brokers. The embedding itself is S4.3a's, since rows 7 and 8 decide through it; what
  is left here is running the walk in the broker and whether that scales. The Rust port could link
  the kernel instead of hosting the WASM artifact, at the cost of building QuickJS, so the measurement
  covers both.
  *Exit:* `benchmarks/janus` measures the walk over N consumers and M provider versions in the WASM
  embedding and linked natively, and an ADR confirms or replaces the broker notes' §3c recommendation
  on those numbers (§12's open question).
  *Done 2026-11-18* ([ADR 0095](decisions/0095-recompute-a-missing-report-for-the-pair-a-broker-is-asked-about-in-its-wasm-engine-and-never-a-whole-fleet-at-once.md)):
  - `benchmarks/janus/src/fleet.rs` generates a fleet: one provider of 40 operations whose shape at
    each of 10 versions the engine records, and 50 consumers' v3 pacts of 5 to 100 interactions,
    every interaction with findings. It answers one pair as ADR 0092 decision 5 does (5, 50 and 500
    interactions, and 50 against a 400-entry shape), a stored report decided again, a new shape's 50
    reports, and all 500 pairs on one thread and on four, in the WASM embedding and linked natively.
    The numbers are on the trend chart, and `benchmarks/results/` holds this machine's.
  - WASM costs 1.2 to 1.3 times native; the cost is linear in interactions, about 0.6 ms each in
    WASM, and a fleet's cross-product in pairs, which threads divide. ADR 0095 confirms the notes'
    §3c: both brokers recompute through the WASM artifact, a missing report for the pair a decision
    needs and no other, within a time budget past which the pair is unanswered and computed off the
    request. Nothing recomputes a fleet at once. S4.3d and S4.3e build it.
  - Not foreseen: every interaction compiled every entry's selector again. Each is now compiled once
    per check, which made a large pair 40% faster and the cross-product 30%, with no verdict changed,
    and an invalid selector is reported once. Selection is still interactions × entries, 60% of a walk
    over 80 entries: that is S4.11.
- **S4.6 Message interactions in the check and the broker view** — **S**. The walk is
  direction-agnostic, but `janus check` has never run on a contract with messages (S2.12), and a
  message-only provider's shape and decision page are untested (broker notes §12). Recording a
  message's shape is S4.1's: what a `produce-message` hook answers (S1.7) is the provider's own output.
  *Exit:* `janus check` decides a message contract against a provider shape of its `message` part, in a
  `check` test, and S4.3's demonstration includes a message-only provider.
  *Built 2026-11-13* (ADR 0090), its demonstration S4.3's:
  - `janus check` already decided a message's `metadata` and `body`; what was missing was a shape to
    check against, and a way to name a message's operation. ADR 0090 decided both, as the half of
    S4.8's identity question S4.6 relied on. A message's selector is over the part that starts its
    exchange: a synchronous message's `request`, and an asynchronous message itself, a metadata member
    naming its queue or a body member naming its kind. A selector reads a content slot as the
    document its declared type decodes to.
  - The kind `message`, which no transport serves, is recorded as `produce-message` hooks produce it,
    an unlabelled body read by its metadata's `contentType` as a verification reads it. `observe`
    takes `kind`, so one session records a provider's HTTP answers and its messages into one shape.
    Both SDKs' recorders have `observeMessage`, taking the `Message` their message producers return;
    four conformance cases cover it, and `live/recorded-message-shape` pins the shape both write.
  - The exit's test is `cli/tests/cli.rs`'s `check_decides_a_message_contract_against_the_shape_of_its_message`:
    pact-js's message pact, and the contract it upgrades to, are each matched by their queue and blocked
    on the empty list the consumer never tested. `engine/kernel/tests/provider_shape_messages.rs` checks
    the pinned shape against the same pact, a synchronous message selected by its request, and a
    selector over a body member.
  - Not foreseen: `janus check`'s reason for decided findings said the provider "may produce
    responses", which a message-only pair has none of; it says "what this consumer has not tested".
  - Budget: the TypeScript idiomatic layer moved from 1,350 to 1,400 lines, for `observeMessage`.
- **S4.7 Comparing the built-in components' operators** — **S**. Added 2026-11-12. Stages 1–3 added
  operators the built-in components own: `http:status-class`, `http:media-type` and `http:list`
  (ADRs 0057, 0071, 0082), and the `pact` component's (ADR 0073). The walk treats every component
  operator as opaque (shape spec §8), so a recorded `Content-Type` against an upgraded pact's
  `http:media-type` is a `review`, whatever the values. It has not shown yet only because the one
  recorded shape has a body and no headers or status. Component-interfaces spec §7.5 says how an
  operator declares a comparability class and how the walk asks it through `matcher/compare`; none of
  it is built. Build it, and give each built-in operator a class. A provider's finite set of values
  against any component operator can also be decided as task 9.2 decided `regex`: by running the
  operator's own matcher on each value. A `pact` operator nobody implements stays opaque.
  *Exit:* the kernel's subsumption tests decide each built-in operator against a literal, itself and
  its neighbours, and `janus check` passes an upgraded pact's `Content-Type` against a recorded
  `application/json`.
  *Done 2026-11-12* (ADR 0087):
  - The native matcher binding answers `comparability` and `matcher/compare`, and the walk asks the
    engine's contributions. A finite provider against a declared component operator is decided by that
    operator's own action, as task 9.2 decided `regex`; anything wider is the component's `compare`.
    The HTTP component declares `http:status-class`, `http:media-type` and `http:list` `exact` and
    `http:path` `conservative`. `engine/kernel/tests/subsumption_components.rs` decides 35 pairs, and
    the sample provider's recorded shape against its pact reports M5's three findings and no review.
  - Not foreseen: `janus check` loads no declared component, so a third party's operator stays opaque
    there whatever it declares, and forwarding `matcher/compare` over the component pipe would have no
    caller. That is S5.7. And `live/recorded-shape`'s 404 body was not the sample provider's: its
    `error` is `not-found`, which the case now records.
- **S4.8 Deriving shapes for message interactions from AsyncAPI** — **M**. Added 2026-11-13. S4.2 derives
  an HTTP provider's shape from the document it already publishes; a message producer's is an AsyncAPI
  document, and nothing derives one. The payload is the easy half: AsyncAPI's Schema Object is a JSON
  Schema superset, so S4.2's mapping, and its reporting of each lossy one, is reused as another front end
  on the same tool. Each operation's message headers become the `message` part's `metadata`, and its
  payload the `body`. Only what the documented application sends is a provider shape: `action: send` in
  AsyncAPI 3, and `subscribe` in 2.x, whose verbs are inverted. A request/reply operation (AsyncAPI 3's
  `reply`) is a synchronous message (ADR 0067), with its request as the selector.
  The hard half is identity, and an ADR decides it first. [ADR 0090](decisions/0090-name-a-messages-operation-by-the-message-itself-and-record-it-as-produce-message-hooks-produce-it.md)
  decided it on 2026-11-13, for S4.6: a message's selector is over the part that starts its exchange, an
  asynchronous message's own metadata and body, and an importer writes one only from what a message
  carries (decision 7), leaving which AsyncAPI constructs fix a value to this item. As it stood before:
  ADR 0025's selector matches over the slots
  that identify an operation, and an asynchronous message has no request: what identifies its operation
  is the channel's address and which of the channel's messages it is. A Janus contract records neither,
  unless the consumer wrote them into `metadata` (ADR 0068 left a message's transport out until S6.2),
  and a v1–v4 message pact names its message by description alone. Without a decision every derived
  entry is `not-published`, which is what ADR 0025 was written to end, and its tripwire names this case:
  a provider that cannot identify an operation from its request slots argues for a transport-owned
  operation. A message whose kind is a header and a body member together is ADR 0086's tripwire too.
  The same ADR decides how S4.1's recorder names a message's operation, which S4.6 relies on and
  ADR 0086 does not say (ADR 0090 decisions 1 and 3, which found its tripwire does not fire).
  A payload in another schema format (`schemaFormat`) waits for a component for
  its content type: protobuf for S5.2, which proves the importer is not JSON-shaped, and Avro for S6.9.
  *Exit:* an AsyncAPI 3 document and a 2.x one for the same producer import into one shape, which
  `janus check` matches to a message contract by selector and decides as S4.6 does; each lossy mapping
  is reported; and a request/reply operation is checked against a synchronous message.
  *Done 2026-11-13* ([ADR 0091](decisions/0091-derive-a-message-producers-shape-from-asyncapi-selected-by-the-values-its-messages-fix.md)):
  - `janus derive` reads AsyncAPI 2.x and 3.0 through the schema mapping S4.2 built, now its own
    module beside each document's front end. Only what the application produces is derived: a message
    it sends (3.0 `send`, 2.x `subscribe`) and a reply it answers a request with (3.0 `receive` with a
    `reply`). Each is an entry whose `message` part is the headers as `metadata`, with the message's
    content type as `contentType` (`http:media-type`, as `janus upgrade` writes a v3 message's), and
    the JSON payload as `body`. Traits are merged as each version says.
  - A selector is the values a message fixes: a header or payload member whose schema allows one value
    (`const`, or an `enum` of one). A reply's selector is its request's. The address selects only where
    a header fixes it, as pact-js's example's provider documents its `queue`. A message that fixes
    nothing is `selector-empty`, two entries one message could select are each `selector-ambiguous`,
    and a payload in Avro or protobuf is `schema-format-unread`. S5.12 leaves a protobuf payload so,
    since AsyncAPI has no settled way to name the message (ADR 0123 decision 5); Avro waits on S6.9.
  - `cli/tests/derive.rs` is the exit: an AsyncAPI 3.0 document and a 2.6 one for pact-js's message
    example's provider (`cli/tests/cmd/fixtures/asyncapi/order-provider.asyncapi-*.yaml`) derive
    byte-identical shapes, which `janus check` matches to the example's pact by its queue and which find
    what S4.6's recorded shape finds, and one more: a `number` total may be an integer, which the
    consumer's `decimal` does not admit. A request/reply operation's reply is checked against a
    synchronous message selected by the request's `type`, and found to admit a null `name`. The
    mapping documents' two tying entries are shown to leave a consumer's message `not-published`. The
    trycmd cases `derive-asyncapi*.toml` pin the output.
  - Not foreseen: AsyncAPI's `discriminator` is the property's name, not an object, which the shared
    mapping now reads too.
- **S4.9 Recording an HTTP provider's shape in the WASM engine** — **S**. Added 2026-11-16, for S4.10.
  `provider-shape-session/observe` reads an observation through what the transport for its kind
  declares (ADR 0086 decision 3): which part answers, the outcome slots that keep a 404 from widening
  a 200, and the credential members recorded only as present (ADR 0074). `janus-engine.wasm` registers
  no transports (ADR 0062, ADR 0092), so inside it an `http` observation is `component-unavailable`;
  only the kind `message`, whose declarations are built in (ADR 0090 decision 3), records. The HTTP
  component's declarations are not I/O, but they are methods of its transport, behind the `transport`
  feature the WASM build leaves off. Move them out, and have the WASM engine use them, as ADR 0092
  brought in the component's matchers. An ADR decides first how the kernel holds a kind's declarations
  with no transport: a registry the recording reads before the transports, or a transport with no
  serve or drive role whose `start-transport` fails by name, which `engine/hello` would then list.
  [`provider-shape-plugin.md`](provider-shape-plugin.md) §4 has the detail.
  *Exit:* the sample provider's answers recorded through `janus-engine.wasm` under the `wasmtime` crate,
  as `engine/component-host/tests/engine_wasm.rs` runs it, give the shape the native engine records from
  the same observations, byte for byte, credential members included.
  *Done 2026-11-18* ([ADR 0094](decisions/0094-hold-what-a-transport-kind-declares-apart-from-the-transport-so-an-embedding-with-none-can-record-it.md)):
  - The kernel holds what a kind declares, its exchange parts, outcome slots and credential members,
    as `KindDeclarations`, and an embedding with no transport for a kind registers them with
    `Engine::register_kind`. A transport registered for the kind still declares it, and the kernel
    registers `message` itself, so the built-in kind is no longer a special case. A registered kind
    is not a transport: nothing is declared in-tree, `engine/hello` is unchanged, and
    `start-transport` for it is still `component-unavailable`.
  - `pact_janus_component_http::kind` is HTTP's declarations, built without the `transport` feature.
    `HttpTransport` answers from it, and `janus-engine.wasm` registers it for `http`.
  - `engine_wasm.rs`'s `under_the_wasmtime_crate_it_records_a_provider_shape_as_the_native_engine_does`
    is the exit: the sample provider's answers, fetched through the HTTP transport's drive role with a
    `Set-Cookie` added to the 404, recorded through the artifact and through the native engine, every
    frame the same, `finalise`'s shape included, and no frame repeating the cookie.
    `provider_shape_by_operation.rs` checks the registry natively.
  - Not foreseen: redaction asked the registered transports too, so a v1–v4 pact upgraded in the
    artifact kept its `Authorization` and `Set-Cookie` values, which `janus upgrade` redacts. It now
    reads the registered kinds as well, and `engine_wasm.rs` upgrades one pact both ways.
- **S4.10 A provider-shape plugin for Drift** — **M**, as S4.10a (HTTP) and S4.10b (messages). Added
  2026-11-16. Drift runs test cases against a provider from its OpenAPI or AsyncAPI document, and its
  plugins are WASM components. A Drift plugin that records each answer into a provider shape gives a
  Drift user a `recorded` shape with no SDK provider test, and is the offline artifact's first host
  that is not a broker (ADR 0023 decision 2). [`provider-shape-plugin.md`](provider-shape-plugin.md) is
  the proposal: the plugin takes `janus-engine.wasm` as a release pinned by digest, and is composed
  with it at build time (`wac plug`), since a WASM guest cannot host WASM (ADR 0013). Drift's events carry what
  the recorder needs: each operation's method and path template (`file:loaded`), each test's target
  (`testcase:loaded`), and the answer (`operation:invoked`). So a Drift test names no operation, and the
  selector comes from the OpenAPI document, as `janus derive`'s does.
  *Where it lives, changed 2026-11-18:* in this repository, written as any third party writes a Drift
  plugin, not in Drift's `Plugins/` as the proposal's §1 says. Drift's plugin interfaces and an SDK
  for user-provided plugins (`drift-plugin-sdk`) are being prepared for publishing; until they are
  released there is nothing a third party can build against, so S4.10 waits on that release, and
  the proposal's §1 and §2 are checked again against what is published. It is like S6.7's adapters, a recorder fed by a framework that knows
  the operation, but it embeds the engine rather than reaching it through an SDK.
  - **S4.10a HTTP**, on S4.9. *Exit:* Drift test cases against `samples/order-service/openapi.yaml`,
    exercising the answers the sample provider's own tests exercise, record a shape through the plugin,
    and `janus check` on it and the sample provider's pact reports what the checked-in recorded shape
    reports: the `CANCELLED` status and the empty list.
  - **S4.10b Messages**, needing no engine change: an async operation's answer is recorded as the kind
    `message`, selected by the values the message carries (ADR 0090 decision 1), the selectors
    `janus derive` writes from the same AsyncAPI document (ADR 0091). *Exit:* the same, for pact-js's
    message example's provider, against the AsyncAPI document `cli/tests/derive.rs` derives from.
  - Open, in the proposal's §8: Drift has no event that ends a run, so where `finalise` is called; and
    whether shapes from several runs are merged, which natively is the engine's host's job and the
    WASM engine has no host for.
- **S4.11 Selecting a provider-shape entry without trying every one** — **S**. Added 2026-11-18, by
  S4.5. A check tries every entry's selector against every interaction (ADR 0025), so its cost is
  interactions × entries: over an 80-entry shape selection is 60% of the walk, and five times the
  entries made a 50-interaction check 3.4 times slower (ADR 0095). A large provider's shape against a
  large contract would take seconds a pair, which a broker computing on read cannot wait for. The
  kernel can narrow the candidates without knowing HTTP: an entry's selector slots that are
  `equality` (a method, an outcome slot's status) are literals it can index by, and a component
  operator could offer a key of its own (`http:path`'s literal prefix), which is a component-interfaces
  change and needs its ADR. Which entries an interaction selects must not change.
  *Exit:* `subsumption-pair-50-wide-shape` costs within 1.5 times `subsumption-pair-50` in both
  embeddings, and every subsumption test and corpus case gives the same report.
  *Done 2026-11-18* ([ADR 0096](decisions/0096-narrow-the-entries-a-check-tries-by-what-each-selector-fixes-and-a-prefix-an-operator-declares.md)):
  - Each entry's selector fixes constraints, compiled with its plan once per check: an `equality`'s
    scalar at a slot or under it, and a prefix a component operator declares through a new, optional
    `matcher/prefix` (component-interfaces spec §7.6). The HTTP component declares `http:path`'s, the
    template's text before its first parameter. A constraint passes over an entry only where its plan
    would certainly refuse, so the plans still decide which entry is selected. An interaction's
    recorded values are decoded once per check, not once per entry.
  - Each interaction's share of a 50-interaction check is 203 µs against 80 entries and 269 µs against
    400 natively (1.32 times; it was 427 and 1,358 µs, 3.2 times), and 268 and 337 µs in WASM (1.26
    times). A 500-interaction pair and a fleet's 500 pairs check in about half the time they took.
    Every kernel test gives the same report; `provider_shape_by_operation.rs` adds templates that share
    their text up to a parameter, and `select.rs` what a constraint may refuse.
  - Not as the plan said: the exit measured the whole check, and reading a document five times the
    size costs five times as much, which no narrowing removes. `benchmarks/janus` now records a check
    of the same documents with no interactions (`read_median_us`) and each interaction's share of the
    rest (`per_interaction_us`), and the exit is held on the share. Reading is now half of a check
    against 400 entries, and a broker pays it once a pair.
  - Not foreseen: `subsumption/check` read a provider shape by writing it out as text and parsing it
    twice. It reads the document the frame holds, which makes reading a fifth cheaper.

**Done when** the demo's loop runs against each broker built from S4.3's series, the Ruby Pact Broker
and its Rust port, with a provider shape recorded from a provider's own test suite (S4.1).

### Stage 5: Plugins as the core design — **L**

The component model, opened to the ecosystem.

- **S5.1 WASM components, generally available** — **L**: the interfaces, the loader, OCI
  distribution, and **signing and verification** of component artifacts, which the prototype never
  did. First decide findings 15 (recording which components took part, with their digests), 16
  (registry credentials, which 2.7 says a run must not take from the environment) and 17 (artifacts
  published with `wkg`). Split 2026-11-19 into four. Finding 16 was closed by S1.27 (ADR 0052), and
  the loader's in-process grants, deadlines and digest pinning (X.5's first half) were built in tasks
  8.1 and 8.2. "Generally available" invites third parties to depend on the component interface,
  which S5.4 and S5.3 still change, so the declaration comes after them:
  - **S5.1a Recording the components that took part** — **S**: finding 15. A contract and a
    verification summary name each declared component a session or run loaded: its name, its version
    and where its bytes came from, by the digest a declaration would pin. *Exit:* the CSV consumer's
    contract and a verification run with the CSV component both name it with its digest, and a
    contract merged from two test files names what each loaded.
    *Done 2026-11-19* ([ADR 0097](decisions/0097-record-each-declared-component-a-session-or-run-loaded-by-the-digest-a-declaration-would-pin.md)):
    - A contract's `metadata.components` and a summary's `components` list each declared component
      loaded, not only the ones called, since what a session loaded follows from its configuration.
      Each gives its handshake's name and version and its `source`: the kind, an `oci` reference
      without its digest, and the digest a declaration would pin, a file's own SHA-256 included. A
      file's path is never written. With no components declared, a contract's bytes do not change.
    - The engine's own version is not written: every release would change every contract's bytes.
    - A loader says where it found the bytes (`Loaded::fetched`); the WASM loader does for both of
      its sources. A merged contract lists what each writer loaded, two builds of one component both.
    - `csv_component.rs` checks the CSV consumer's contract and a verification's summary,
      `oci.rs` a run's record of a component pinned in a registry, and `merge.rs` the merge.
  - **S5.1b Components published with `wkg`** — **S**: finding 17, ADR 0021's tripwire. The loader
    accepts the CNCF Wasm OCI layout as well as Janus's own, refusing a non-Janus artifact from its
    config's WIT exports before fetching its layer where the config lists them. *Exit:* the CSV
    component pushed with `wkg oci push` loads, pinned by digest, and a CNCF artifact of another
    component is refused as `not-a-component` before its layer is fetched.
    *Done 2026-11-19* ([ADR 0098](decisions/0098-accept-a-component-published-in-the-cncf-wasm-layout-recognised-by-the-pipe-its-config-says-it-exports.md),
    superseding ADR 0021 decision 1):
    - `wkg` 0.16.2 writes the pipe's name, `pact:janus-component/pipe@1.0.0`, into its config's
      `component.exports`, so the early refusal ADR 0021 wanted holds for the CNCF layout too, at the
      cost of fetching the config. A config with no `component` is a module. The CNCF config has no
      name or version, so the handshake alone says which component an artifact is, and
      `janus component pull` names it from the handshake for either layout.
    - `tests/oci.rs` pins the layout `wkg` writes and pushes with `wkg` itself when `JANUS_WKG` names
      one, which CI's Linux job installs, pinned. The pull also works against `registry:2`. The test
      registry learned chunked uploads (`PATCH`), which `wkg` sends.
    - Not foreseen: `wkg` writes a timestamp into the config, so every push of the same bytes is a
      new digest to pin, where `janus component push` gives one.
  - **S5.1c Signed components** — **M**: X.6. Sigstore signatures, attached to an artifact through
    OCI referrers. A declaration names the identity it trusts, the loader verifies it at pull and at
    load, and the record S5.1a writes carries the identity it verified. The ADR decides the verifier,
    where the trust root comes from offline, and what an unsigned component does by default.
    *Exit:* a component signed keylessly in CI loads under a declaration naming that workflow's
    identity, and is refused under any other, or with its signature removed.
    *Done 2026-11-19* ([ADR 0099](decisions/0099-verify-a-components-sigstore-signature-found-as-an-oci-referrer-against-the-signer-its-declaration-names.md)):
    - An `oci` source's `signature` names an `issuer` and an `identity` or an `identity-pattern`, which
      must match the whole identity. The loader lists the manifest's referrers (the referrers API, else
      the referrers tag schema, as `registry:2` needs) and verifies each Sigstore bundle offline with
      `sigstore-verify`. A bundle counts when it is a DSSE statement about the manifest digest, `cosign
      sign`'s or SLSA provenance. The load fails as `signature-missing` or `signature-untrusted`
      otherwise. This happens after the digest and before compiling, at load and at `janus component
      pull`, which takes cosign's flag spellings and reports who signed.
    - The verifier: `sigstore-verify` 0.16, the Sigstore project's own, on a `ring` provider, since the
      workspace builds no aws-lc. The trust root: the public-good instance's, as that crate carries it,
      or a declared `trusted-root` file, so a run fetches nothing from Sigstore. Unsigned is the
      default: a declaration with no `signature` loads as before.
    - The record S5.1a writes has `signer: { identity, issuer }` in a component's `source`.
    - `tests/signature.rs` verifies against a Sigstore made per test (a CA with an SCT-issuing CT log
      and a Rekor log, `tests/support/sigstore.rs`), declared as a trusted root, with nothing relaxed.
      `signed_keylessly_in_ci` is the exit itself: CI's Linux job signs the CSV component with
      `cosign` 3.1.4 as its own workflow and loads it, refused under another identity and with no
      signature. It runs where GitHub mints an OIDC token, so not on a fork's pull request.
    - Not foreseen: a pinned component whose signature verified loads again from the cache with no
      request, which needed the referrers a load found remembered beside the blobs. Each bundle is
      verified again on every load.
  - **S5.1d Generally available** — **S**, after S5.4 and S5.3: the component interfaces declared
    stable, and a guide for a component author. Spec §10.3 specifies signature verification since
    S5.1c. *Exit:* a component written from the guide alone is published with `wkg`,
    signed, declared, and recorded in a contract and a verification summary.
    *Done 2026-11-22* ([ADR 0104](decisions/0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md)):
    - Generally available means content and matcher components over the WASM binding: the WIT world,
      the schemas and semantics of `component/*`, `content/*` and `matcher/{apply,compare,prefix}`, the
      declaration, the artifact layouts, signing and the record of what was loaded, evolving only
      additively. Not the native binding's Rust API, nor the subprocess binding until S5.5.
    - Not foreseen: the specification promised more than any engine calls. A declared component's
      generators and variant dimensions are asked for by nothing, the WASM loader binds no hook or
      transport, and the component conformance corpus of spec §9.4 did not exist. A handshake declaring
      any of the first four now fails to load as `component-invalid`, where it loaded and was silently
      unused. Generators and variant dimensions are S5.9, hooks S5.13, a WASM transport S5.15 and the
      corpus S5.10; the specification says so where each is described.
    - `Documentation/component-author-guide.md` takes an author from an empty directory to a published,
      signed, declared and recorded component, linking the specification for each rule.
    - The exit's author was a fresh agent, told to read the guide and what it links and nothing else.
      It wrote `third-party/janus-ndjson`, an `application/x-ndjson` content component with 30
      frame-level tests, that loaded, served and verified on the first try, and reported 17 findings,
      every one answered in the guide (ADR 0104's consequences list them). The largest was that the
      guide showed an interaction where verifying needs a contract. None needed an engine change.
    - `engine/component-host/tests/ndjson_component.rs` is the exit: the component pushed with
      `wkg oci push` (when `JANUS_WKG` names one, as CI's does), signed, declared by digest and signer,
      served by a mock, verified against providers that keep and break its shape, refused under another
      signer, and recorded with its digest and signer in the contract and the summary. CI holds the
      component to clippy and its own tests, as it does `janus-csv`.
- **S5.2 A bridge for today's pact-plugins** — **L**, at least the protobuf/gRPC one, so no existing
  user loses a plugin. This closes S1.8's refusal. Split 2026-11-23 into eight by
  [ADR 0106](decisions/0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md)
  (a ninth, S5.2i, came from ADR 0111): the bridge is `janus-plugin-bridge`, a child process in a workspace of its own, built on
  `pact-plugin-driver`, so gRPC, protobuf and the driver stay out of every Janus binary. It speaks the
  subprocess binding to the engine, one process and one component (`pact-plugin-<name>`) per plugin.
  S4.2's protobuf half is not the bridge's, because a plugin cannot decode: it is S5.12.
  - **S5.2a Where the bridge runs, and what it bridges** — decision. *Done 2026-11-23* (ADR 0106).
  - **S5.2b The subprocess loader** — **M**, moved from S5.5. Spec §9.3, built: spawn a `subprocess`
    source, frames over stdio with `Content-Length`, a deadline per call that ends in a kill,
    `component-exited` when stdout closes, an empty environment plus the `env` grant, and the process
    exiting on stdin EOF. It decides finding 20 (what a source's command is: an `args` array beside
    `reference`, resolved against the configuration's directory, is the leading option) and finding 18
    (out of process the unit of recreation is the process, and the loader says which instances went with
    it). Spike 8.3's loader is at `b8d5010`. `janus component check` takes a subprocess declaration as
    well as a `.wasm`, so the S5.10 runner holds this binding too.
    *Exit:* a component written in another language loads in `janus-engine` and `janus` on Linux, macOS and
    Windows, passes its conformance cases through the `subprocess` binding, and passes spike 8.3's
    containment tests.
    *Done 2026-11-23* ([ADR 0108](decisions/0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md)):
    - Finding 20: a `subprocess` source is `reference` (the program), `args` (passed through no shell) and
      `cwd`, an `exec` hook's spelling. The configuration loader gives a source with no `cwd` the
      configuration's directory, so `args: [components/csv.mjs]` means one file from anywhere; a bare
      program name is the engine's `PATH`'s. A `digest`, `auth` or `signature` on one is refused.
    - Finding 18: out of process the unit of recreation is the process (spec §3.4). A timeout kills it, an
      exit is `component-exited` at once, and the error names the transport instances that went with it
      (`details.instances`); a later call on one fails at once with `details.lost: true`. A process that
      comes back as another version is `component-malformed`. A frame no call can own, while one call
      waits, fails that call at once (spike 8.3 finding 3).
    - `engine/component-host`'s `SubprocessLoader`, which `janus` and `janus-engine` register, so
      `engine/hello` lists `subprocess`. Content and matcher calls go through `wire::PipeClient`, transport
      calls through the new `wire::TransportClient`; a `poll-inbound`'s own wait is added to its deadline.
      The exchange loop now logs why an instance stopped serving.
    - `third-party/janus-csv-js` is the CSV component written again in dependency-free JavaScript. It
      passes `third-party/janus-csv/conformance/`, the Rust component's own 12 cases, through the
      subprocess binding, and `janus verify --config` verifies the CSV contract with it.
      `janus component check --config <file> <name>` runs a declared component's cases through the binding
      a run loads it with.
    - `engine/component-host/tests/subprocess.rs` holds spike 8.3's containment tests against
      `tests/fixtures/subprocess/misbehaving.mjs`: a hang and a busy loop at their deadline, an exit at
      once, a malformed frame, stray stdout, EOF on drop, the `env` grant, `cwd`, and one hung call taking
      every instance with it and saying which. `cli/tests/janus_engine.rs` kills `janus-engine` and sees
      its component exit. CI sets up Node on all three systems; the tests skip without it elsewhere.
  - **S5.2c The bridge and its handshake** — **M**. `plugin-bridge/` with its own lockfile, loading one
    plugin through `pact-plugin-driver` and answering `component/hello` with its catalogue translated
    (ADR 0106 decision 4), and `matcher/apply` of `compare-contents` with `CompareContents`. CI runs it
    against plugin binaries pinned by digest and cached, never installed from the index during a test.
    *Exit:* `janus component check` passes the bridge's cases against pact-plugins' CSV plugin and the
    protobuf plugin.
    *Done 2026-11-26* ([ADR 0109](decisions/0109-a-bridged-plugins-content-matcher-is-one-compare-contents-action-and-its-catalogue-a-handshake-capability.md)):
    - `plugin-bridge/` is `janus-plugin-bridge <plugin> <version>`, a workspace of its own on
      `pact-plugin-driver` 1.2.7, excluded from ours. It loads the plugin at the handshake and is
      `pact-plugin-<name>` at the loaded plugin's version; a plugin that cannot be loaded, or arguments
      that name none, are `unavailable` there, with the driver's causes as the `chain`. It shuts the plugin
      down when its stdin ends.
    - The handshake implements `matcher` and contributes one action, `<component>:compare-contents`, when
      the plugin registers a content matcher. Every catalogue entry is described under the `pact-plugin`
      capability (spec §9.3.1, the handshake schema's `PactPluginCapability`): its type, key, values, the
      `content-types` patterns a content matcher claims, and the `action` a served entry is reached
      through. Transports and generators are described and not contributed (S5.2e–S5.2g).
    - `compare-contents` takes the actual body as the value under test and one argument, what the pact
      says about the body: `content-type`, `expected`, `rules` in the v4 pact form, `allow-unexpected-keys`
      and `plugin-configuration` (`interaction`, `pact`). It builds the request as the driver's
      `match_contents` does, and reads whatever the plugin answers as that call does: mismatches are one
      `error` whose message names each by the plugin's path, and whose `mismatches` keep each whole; how
      the engine reports them is S5.2d's. A plugin the call cannot reach is not a mismatch: the call is
      `unavailable` and the bridge exits, so the engine starts a new one (`tests/bridge.rs` kills the CSV
      plugin to see it).
    - `plugin-bridge/conformance/` holds cases for the CSV plugin (interface 2), the protobuf plugin
      (interface 1, from the area-calculator example) and `lines`, a Lua plugin in
      `tests/fixtures/plugins/` the driver runs in the bridge's process, so the bridge's own tests download
      nothing. `plugin-bridge/pact-plugins.json` pins the CSV 0.1.0 and protobuf 0.8.1 releases by digest
      for five platforms, and `.github/scripts/pact-plugins.sh` installs them; CI's `rust` job runs the
      bridge's tests and its cases, through `janus component check --config`, on Linux, macOS and
      Windows.
    - Not done, on purpose: no engine declares a bridge for a pact yet, nor compiles a body to the action
      (S5.2d); the plugin's mismatch paths are its own, untranslated.
  - **S5.2d Verifying a v1–v4 pact's plugin content** — **M**. The legacy compiler compiles a body whose
    content type a plugin claims to `compare-contents`, and an ADR decides how one action reports
    several located mismatches (plan grammar §2.3). `janus verify` adds a bridge declaration for each
    plugin a pact names (ADR 0106 decision 5), a request body is generated through `GenerateContent` as
    today, and ADR 0045's refusal stays for an engine with no bridge.
    *Exit:* S1.1 fixtures for pact-plugins' CSV example (HTTP) and protobuf example (a message), whose
    verdicts agree with today's verifier's. This is stage 5's "a protobuf plugin runs through the bridge".
    *Done 2026-11-26* ([ADR 0110](decisions/0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md)):
    - One node, several mismatches: plan-grammar §2.3's `error` may carry `mismatches`, each a `message`
      and an optional `at`, the node's own words for where inside the value under test. A run reports
      each as a mismatch of its own, at the node's path, with the engine protocol's new `Mismatch.at`; the
      report writes `<path> (<at>): <message>`. The bridge's entries are located `at`, not `path`.
    - `engine/kernel/src/legacy/plugins.rs` reads the run's bridges from their handshakes' `pact-plugin`
      capability, which a loaded component now keeps (`Resolved::capabilities`), unread outside the legacy
      layer. A plugin interaction keeps its HTTP or message interaction, and is verified when its bridges
      can verify all of it: a response body or message contents a content matcher claims compiles to
      `<component>:compare-contents` (`LegacyBody::Plugin`) with the pact's argument, its slot declared as
      octets so the plugin gets them as sent. Otherwise it is refused by name, `details.why` saying
      `no-bridge`, `transport` (S5.2e), `rules` (S5.2g) or `kind`.
    - `options.plugin-bridge` on `verification/verify` and `verification/explain` says how to start the
      bridge; the engine declares `pact-plugin-<name>` for each plugin a pact's metadata names, at its
      highest named version, unless the run declares that name. A broker's or URL's pact is declared for
      when it arrives, its bridge loaded through the scope's loaders before anything runs. `janus verify`
      and `janus explain` set it from `JANUS_PLUGIN_BRIDGE`, else a `janus-plugin-bridge` beside `janus`,
      granting the driver's variables and a 30 s deadline.
    - A request body with generators, whose type a content generator claims, is filled through the
      bridge's new `<component>:generate-content` before it is sent, as today's verifier fills it; one with
      none is sent as recorded. A component's `value` of octets is read as octets.
    - `corpora/verifier/plugins/`: the CSV example's pact (HTTP, its request body generated by the plugin)
      and the protobuf JVM example's message pact, each passing and failing, all 12 verdicts agreeing with
      `pact_verifier_cli` 1.5.0. CI's `verifier-diff` job installs the pinned plugins and builds the
      bridge. `Documentation/verifier-migration.md`'s plugins section says what now matches.
    - Not done, on purpose: an SDK's verifier sets no `plugin-bridge` yet, so a plugin pact in a provider
      test is refused as before (S5.2h); and a bridge whose plugin is not installed and cannot be installed ends
      the run, as any declared component that cannot load does, where today's verifier ends it too.
  - **S5.2e Plugin transports in verification** — **M**. A plugin's `transport` entry as a Janus
    transport kind, driven through `PrepareInteractionForVerification` and `VerifyInteraction`, and an ADR
    deciding how a verdict the plugin reached becomes a verification result without the engine comparing
    the same parts again.
    *Exit:* an S1.1 fixture for pact-plugins' gRPC area calculator, agreeing with today's verifier.
    *Done 2026-11-26* ([ADR 0111](decisions/0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md)):
    - A plugin's transport is a kind the bridge contributes, in the drive role, with exchange parts `request`
      and `response`; its catalogue entry under `pact-plugin` names the `kind` and the action
      `<component>:verdict`. One `transport/send` is the whole exchange: its `request` part carries `pact`
      (the v4 pact holding the one interaction, with the pact's metadata), `key` and `provider-state`, and
      the bridge asks the plugin to prepare the request and then to verify the interaction, with the context
      today's verifier builds and a drive instance's `headers` in the request's metadata. The reply's one
      slot, `verdict`, is the plugin's answer. A plugin that answers either call with an error is the send's
      `transport-failed`; one the bridge cannot reach is `unavailable`, and the bridge exits.
    - The legacy compiler compiles an interaction carried over a bridged plugin transport to one node, the
      bridge's `verdict` action on `$.response.verdict`, and nothing else: the plugin compared the
      exchange, and nothing is compared twice. Each of the plugin's mismatches is reported with its path as
      `at` (ADR 0110), and `janus explain` shows the same plan.
    - A `target.transports` binding may be `optional`: held when no component provides its kind, started the
      first time an interaction of its kind is verified if a component loaded by then does (a broker's
      pact's bridge), and no error if none ever does. A plugin transport with no binding of its own is
      started with the run's first binding's options, as today's verifier reaches it at the provider's host
      and port; the bridge reads `host` and `port`, else `base-url`'s. `janus verify` binds each
      `--transports` entry but `http`, and a `--transport` other than `http` or `https`, optionally.
    - `plugin-bridge/examples/area_calculator.rs` is pact-plugins' area calculator, its messages and service
      written as prost and tonic generate them, so it needs no `protoc`. `corpora/verifier/plugins/` holds
      the Go consumer's pact verified against it answering areas, nothing, and a gRPC `INTERNAL` status: all
      six verdicts agree with `pact_verifier_cli` 1.5.0, and CI's `verifier-diff` job builds it
      (`JANUS_AREA_CALCULATOR`). The bridge's tests drive the pinned protobuf plugin against it on Linux,
      macOS and Windows, and `engine/kernel/tests/plugin_transport.rs` drives a stub bridge.
    - Not done, on purpose: a request filter cannot rewrite the request a plugin builds, and no report
      prints a plugin's output lines (S5.2i); a plugin transport's mock is S5.2f's.
  - **S5.2f The consumer side** — **L**. The facades' plugin DSLs (pact-js's `usingPlugin` and
    `withPluginContents`, pact-jvm's), reaching `ConfigureInteraction` through `add-pact-interaction`; a
    mock that serves plugin content and starts a plugin's own (`StartMockServer`); and a form in a Janus
    contract for an interaction a plugin configured (contract-file spec), so the facades' contracts keep
    it. `janus upgrade` then carries such an interaction where ADR 0045 drops it.
    *Exit:* pact-js's plugin example, refused by name in S2.5a, runs on the facade and records a contract
    that verifies through the bridge.
    Split 2026-11-30 into four by
    [ADR 0115](decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md),
    which decides the contract form and how a facade configures an interaction:
    - **S5.2f1 The contract form** — **M**. A body a plugin compares is its bridge's operator, an
      interaction names its plugins, and a plugin's pact configuration is stored once by its digest.
      `janus upgrade` writes the form for plugin content, transports and field-level rules, and
      `janus verify` verifies it, declaring a bridge for each plugin a contract names.
      *Exit:* S1.1's harness verifies every `plugins/` fixture's upgraded contract, where it verifies none
      today, and each difference from the pact is in the upgrade ledger with the item that closes it.
      *Done 2026-11-30* (ADR 0115):
      - `upgrade/pact` takes `options.plugin-bridge`, because only a bridge's handshake says which bodies,
        rules and transports are its plugin's. It converts what a run could verify, as decided by the code
        a run uses, and drops the rest as before, now saying why.
      - A contract's `plugins` and `plugin-configurations` are the kernel's data, and only
        `legacy/recorded.rs` and `legacy/plugins.rs` read them. `verify` and `explain` check each
        configuration against its digest before anything uses it.
      - A fetched document's requirements are now checked after its bridges load. Before, a plugin
        contract from a broker would always have been `component-unavailable`.
      - Found on the way: a recorded exchange's pact holds its request metadata, which ADR 0074's paths
        do not reach, so the first build wrote a gRPC token into the contract. A `match-field` operator's
        `expected` repeats its example in the same way. Both are redacted, by one function that a
        consumer session also writes through.
      - All 30 verdicts of the 13 `plugins/` fixtures are compared, where none were, and 28 agree. The
        other two are `creditcard-request-generator`, whose plugin generator has no contract form until
        S5.14. Each of the seven interactions that fail as a pact and as a contract gives the same detail
        for both. No upgraded protobuf contract is larger than its pact: `protobuf-message`'s two
        messages share one stored configuration.
      - `engine/kernel/tests/plugin_contracts.rs` runs it through the protocol, a broker's contract
        included. Checking requirements without the loaded bridges, or comparing a request open, fails it.
    - **S5.2f2 Recording plugin content** — **M**. The `using_plugin` and `interaction_contents` steps,
      `config.plugin-bridge` on a consumer session, the bridge's `configure-contents`, the HTTP mock and
      messages handed to the test, and pact-js's `usingPlugin`, `pluginContents` and `withPluginContents`.
      *Exit:* S5.2f's.
      *Done 2026-11-30* (ADR 0115, and [ADR 0116](decisions/0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)):
      - Found on the way: `janus verify` had given wrong verdicts on plugin pacts since S5.2d, one of them
        a false pass. ADR 0045 decided from the pact which interactions need a plugin, and a plugin that
        returns no configuration, as MATT does, leaves nothing there to decide by. ADR 0116 has a plugin
        own what its bridge claims, and `verify`, `explain`, `upgrade` and the builder settle that in one
        place, `legacy::plugins::settle`. `plugins/csv-unconfigured` (the false pass), `matt-request` and
        `matt-request-mismatch` are S1.1's fixtures for it. Before the fix, the first two disagreed with
        today's verifier while each pact still agreed with its own upgraded contract, so S5.2f1's
        comparison could not have found this. All 36 `plugins/` verdicts now agree.
      - A session loads a plugin's bridge when a step first names it, and each armed variant carries the
        components its plan runs, so a mock already running uses a bridge loaded later. The bridge's
        `configure-contents` answers as plain data, and `legacy/builder/plugin.rs` sets it up as
        `pactffi_interaction_contents` does.
      - ADR 0116 also corrects ADR 0115, which had a session refuse a plugin's generators. The CSV
        plugin gives one for a response in its own example. A mock has the plugin fill the body each time
        it is served.
      - The exit: `sdks/typescript/test/plugins.test.ts` runs pact-js's plugin example with the pinned MATT
        plugin, whose contract verifies through the bridge, and fails on another message. It also covers
        the CSV plugin and both kinds of message. CI's `verifier-diff` job runs it, and fails if the
        plugins are missing.
      - The real plugins corrected three assumptions: MATT returns no configuration, `pact_models` writes its
        bodies as base64, and the pinned CSV plugin generates nothing for a column given by its number,
        through today's driver too. Turning off claiming by type, filling a body, or giving the
        configuration back each fails `engine/kernel/tests/plugin_recording.rs`.
      - Not done: a plugin's `interaction` entries and markup are not recorded, and `generate-content` is
        given an empty test context, without the mock's address that today's mock gives it.
    - **S5.2f3 A plugin transport's mock** — **M**. An ADR deciding how a mock that takes the whole pact
      before it listens, and matches requests itself, is started, armed and judged in a consumer session;
      then that, and pact-js's `startTransport`.
      *Exit:* a pact-js test against the protobuf plugin's gRPC mock passes and fails as it does today, and
      its contract verifies through the bridge.
      *Done 2026-12-01* ([ADR 0117](decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)):
      - The exit was checked by running 14 scenarios, 11 with the protobuf plugin and 3 with MATT, on
        pact-js 17.1.4 (pact-core 20.2.0) and on the facade, with the same pinned plugins. Both passed
        and failed the same ones, wrote the same interactions, got the same gRPC answers and handed the
        test the same message. This was run once, by hand, and is not in CI. Its failure messages showed
        that the facade left out the place a plugin gives for each mismatch, which pact-js prints, so
        the facade now prints it too. They differ in three ways, as meant: the facade names a method that
        was never called, where pact-js prints nothing; it redacts credentials; and it refuses a transport
        that no plugin provides before the test runs, where pact-js runs the test and then fails it.
      - A transport kind may declare `hosts`. `start-transport` then starts its mock with every armed
        variant of the kind, and the plugin matches and answers its callers itself. The first report stops
        the mock, and what the plugin found is the result of every variant it served. A verdict is read
        as a verifier reads one, by the bridge's `verdict` action. A mock that cannot be asked verifies
        nothing.
      - The real plugins settled how a mock is judged. The protobuf plugin forgets its results when it is
        shut down. The MATT plugin's shutdown says `ok` after a mismatch, so judging as pact-jvm does,
        by the shutdown alone, would pass a failing test. The bridge asks for results and then shuts the
        mock down, and counts what either call finds. MATT also serves what its process last
        configured, whatever pact it is given, so its mock must run in the bridge that configured it.
      - Found on the way: S5.2f1 and S5.2f2 wrote a plugin's rules, its configuration and a transport's
        pact in hash-map order, and the engine's own `pact_models` version into the pact. Upgrading one
        gRPC pact five times gave five different files, and a second run of a recorded test could have
        been a `contract-conflict`. No release had it. All of it is now in name order, the pact keeps
        its own `pactRust`, and a test in `plugin_contracts.rs` fails without that.
      - The engine sees none of a mock's callers, so it learns a credential one sent only from the mismatch
        that quotes it. It removes that, and any in the pact the mock was given, from every result.
      - `sdks/typescript/test/plugins.test.ts` runs pact-plugins' JS gRPC consumer test and pact-js's MATT
        TCP test on the facade. It covers a match, a mismatch, a method that is never called, two methods
        on one mock, the same bytes from a second run, and a credential. The gRPC contract verifies
        against the area calculator through the bridge, and fails when it answers nothing. The gRPC
        client is `node:http2`, so there is no new dependency.
      - Five deliberate faults in the kernel each fail `engine/kernel/tests/plugin_mock.rs`.
      - Not done: HTTP interactions added to a `Pact` whose message test uses a mock are not recorded, where
        pact-js writes them untested.
    - **S5.2f4 pact-jvm's plugin DSL** — **M**. `PactBuilder`'s `usingPlugin` and `with`, and
      `@MockServerConfig` for a plugin's transport, over what S5.2f2 and S5.2f3 build. pact-jvm hands a
      plugin's mock its transport configuration (`transport_config` in the test context), which pact-js
      does not and ADR 0117's mock has no option for, so this item adds it.
      *Exit:* a content test and a gRPC test written for pact-jvm pass on the facade with only their imports
      changed, and their contracts verify through the bridge.
      *Done 2026-12-01* ([ADR 0118](decisions/0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md)):
      - pact-plugins' CSV and gRPC consumer tests pass on the facade with only their imports changed.
        Their contracts verify through the bridge, against a CSV provider and the area calculator, and fail
        when either answers wrongly.
      - pact-jvm 4.7.7 was run first, on those tests and on probes. It does not set up a plugin's answer
        as `pact_ffi` does, and one difference decides verdicts: pact-jvm keeps an HTTP interaction's
        plugin configuration by part, and the FFI compares both bodies with the last. The engine now does
        pact-jvm's set-up when a step asks for it (`library: pact-jvm`,
        `engine/kernel/src/legacy/builder/pact_jvm.rs`). That includes repeating the lists in a message's
        configuration, which pact-jvm does by merging a shared map into itself.
      - Each of the six contracts is what `janus upgrade` writes from the pact pact-jvm wrote, leaving out
        what only the library decides and no plugin reads: a transport pact's key, test name, markup and
        library version. Each of six faults, five in pact-jvm's set-up and one in what the facade asks
        for, fails a test. Only that comparison notices two of them.
      - pact-jvm passed a MATT test with a mismatch, and wrote its pact, which confirms what ADR 0117
        expected. The facade fails that test.
      - `using_plugin`'s version is optional, and so is the bridge's, because most of pact-plugins' JVM
        tests leave it out. A pact or contract always names one, so what `janus verify` loads has not
        changed. A plugin's mock takes `transport-config`. The bridge's test checks that it is put in the
        test context, but none of the pinned plugins reads it.
      - Found on the way: `janus verify` failed a provider that today's verifier passes, in every release
        so far. A v4 body's type had its charset put in lower case as the pact was read, and was then
        compared as written, so `text/plain; charset=UTF-8` did not match itself when the interaction had
        no `Content-Type` header. `janus upgrade` wrote the same check. Both now compare a charset in any
        case. `bodies/content-type-charset-case` is S1.1's fixture, where `version=A` still does not match
        `version=a`, as today. A test from S1.25 expected the failure. It compared only the engine's two
        ways of checking a pact with each other, and both were wrong. It now expects what today's verifier
        does with the same types, which the fixture also holds.
      - `sdks/jvm/plugin-tests` holds the tests, in a project that no release carries, so gRPC and
        protobuf are no dependency of the facade's. The SDK's build compiles them, and CI's
        `verifier-diff` job runs them.
      - Not done: an HTTP interaction's contents are not given to its test, and `PactBuilder`'s
        `expectsToReceive…Interaction` builders are S2.5d's.
  - **S5.2g Matcher-only plugins, and version 2's field operations** — **S**. A plugin that contributes
    only a matcher (pact-plugins' `creditcard`), and `MatchField` and `GenerateField`, which a plugin of
    interface version 2 answers.
    *Exit:* the credit-card example verifies through the bridge, agreeing with today's verifier.
    *Done 2026-11-27* ([ADR 0113](decisions/0113-a-plugins-field-level-rule-and-generator-are-its-bridges-match-field-and-generate-field-on-one-value.md)):
    - A plugin of interface version 2's `matcher` entry is the bridge's `<component>:match-field`, and its
      `generator` entry `<component>:generate-field`, each named as the entry's `action`, each one value
      through the plugin's `MatchField` or `GenerateField` with the request pact-plugin-driver's
      `FieldMatcher` and `FieldGenerator` build for today's verifier. A version 1 plugin's `matcher` stays
      described and not contributed. A rule is named by its key or a longer form of the catalogue key.
    - The legacy layer resolves each `MatchingRule::Plugin` one of the interaction's bridges provides to that
      action, in its own copy of the interaction, the rule's name and values, its `mismatch-type` and its
      slot's `root` becoming the argument; the compiler compiles it to the action on the value at its path,
      on a scalar, object or array, cascaded or not, as `pact_matching` applies one. The bridge hands the
      plugin the value's path as a pact writes it, worked out from the absolute path every application
      carries. A body a content matcher compares keeps its rules for that plugin.
    - A request generator `pact_models` reads as `Generator::Plugin` is filled through the bridge's
      `generate-field` where the other request generators are (ADR 0034), the provider-state values as its
      test context; one that fails sends the recorded value and is reported.
    - ADR 0110 decision 5's `rules` refusal now names the rules and generators no bridge provides, and the
      rest of a plugin interaction is verified.
    - `plugin-bridge/pact-plugins.json` pins the `creditcard` plugin, which has no release, by its Lua files'
      digests at the pact-plugins commit that last changed it; `pact-plugins.sh` installs a plugin pinned by
      `files` on every platform. Its conformance cases (`plugin-bridge/conformance/creditcard/`) run in CI's
      `rust` job. `corpora/verifier/plugins/creditcard-*` are the example's pact passing, failing the Luhn
      check and failing the brand, and a request generator the provider recognises only when fresh: all 8
      verdicts agree with `pact_verifier_cli` 1.5.0. `engine/kernel/tests/plugin_fields.rs` drives a stub
      bridge.
    - Not done, on purpose: a content plugin that delegates a field to a field-level plugin through a
      host callback (proposal 007) is not bridged, since the bridge answers no callback.
  - **S5.2h Releasing the bridge** — **S**. Its files, for the five target triples, built and attested as
    the engine's are, and how `janus` finds an installed one, and how each SDK's verifier does, setting
    `options.plugin-bridge` as `janus verify` sets it (ADR 0110 decision 6). An ADR on whether they are assets of the
    engine's release (ADR 0030's names) or a release of their own (as ADR 0060 made the SDKs').
    *Exit:* a provider with no Rust toolchain installs the bridge from a release and verifies a protobuf
    pact.
    *Done 2026-11-27* ([ADR 0112](decisions/0112-release-janus-plugin-bridge-with-the-engine-and-let-a-verifier-find-it-where-it-is-named.md),
    amending ADR 0030's list of files), with engine 0.8.1, the first release to carry the bridge:
    - An asset of the engine's release, not a release of its own. The bridge and the engine speak the
      subprocess binding, which is not generally available, and S5.2f, S5.2g and S5.2i each change both
      sides of it. Released together, a bridge always matches the engine from its own release.
      `release.yml` builds `janus-plugin-bridge-<triple>` for the five triples in the engine's matrix job,
      from the bridge's own workspace and lockfile, checks it is statically linked, and runs `--version`.
      A release is 23 files.
    - Its version is the engine's: `knope prepare-release` writes `plugin-bridge/Cargo.toml` and refreshes
      its lockfile, and CI's `checks` job fails a bridge whose version differs. The bridge's sources,
      manifest and lockfile ship in the engine's release, so the `Change file` workflow counts them.
      Mixing versions is not supported. The engine does not check the bridge's version, because the
      handshake already says what a bridge can do.
    - `janus` finds it as before, where `JANUS_PLUGIN_BRIDGE` names it or else beside `janus`, and the
      release notes say to put it there. Both SDKs' verifiers declare it as `janus verify` does: from their
      own option (`pluginBridge`; `withPluginBridge(program)`, a `String` as written), else
      `JANUS_PLUGIN_BRIDGE`, which they read as they read `JANUS_ENGINE`. A run's own `plugin-bridge` is
      sent as given. pact-js's and pact-jvm's provider APIs on the facades get it from the variable.
      Behavioural spec `verify`. The cases are `provider/plugin-bridge-declared` and
      `provider/plugin-bridge-as-given`; each SDK tests the variable itself.
    - The exit is `release.yml`'s `plugin-bridge` job, which `publish` needs. On Linux (x86_64 and arm64),
      macOS and Windows, the release's own `janus` with the bridge beside it, the pinned protobuf plugin,
      and a provider in JavaScript (`.github/scripts/scripted-provider.mjs`, answering a fixture's routes)
      run through `without-rust.sh`: `janus verify` passes `corpora/verifier/plugins/protobuf-message`
      and fails its mismatch twin. It passed on all four runners before 0.8.1 was published. The same
      step, run on 0.8.1's `janus` and bridge downloaded from the release, checked against `SHA256SUMS`
      and its attestation, gives the same verdicts.
    - Found by the first rehearsal: `pact-plugins.sh` compared a digest that GNU `sha256sum` had prefixed
      with `\`, because it escapes a file name holding a backslash (`D:\a\_temp`). It now hashes from
      stdin.
    - Not done, on purpose: an SDK does not fetch the bridge as it fetches its engine. Whether a run needs
      one is known only once a pact is read, so fetching first would put a 15 MB download into every
      provider test. ADR 0112's tripwire says when that changes, and the engine pin can then carry the
      bridge's digests.
  - **S5.2i A plugin transport's request filter and output** — **S**. Today's verifier hands the request a
    plugin transport prepared to `--request-filter` (`call_non_http`) before the plugin sends it, and prints
    the plugin's output lines under the interaction. ADR 0111 decision 5 leaves both out: a `before-request`
    hook sees the pact and the interaction's key, and the output stays in the verdict. Decide whether a
    hook may see and change the prepared request and metadata (a second bridge call between prepare and
    verify), and have the report print a verdict's output.
    *Exit:* a provider test whose request filter adds gRPC metadata passes through the bridge as it does
    under today's verifier, and `janus verify`'s report prints the plugin's output lines.
    *Done 2026-11-30* ([ADR 0114](decisions/0114-a-transport-may-prepare-the-request-hooks-see-and-a-send-may-answer-with-output.md),
    amending ADR 0111's decisions 2 and 5):
    - A hook may see and change the prepared request. A transport kind that declares `prepares` builds its
      request in `transport/prepare`, after the states are set up and before `before-request`, and every
      plugin transport the bridge drives does. The hooks see the plugin's request, as `metadata`,
      `binary-metadata` and `body`, with the `--header`s already in its metadata, as today's filter does.
      The send carries what the request was prepared from as `prepared-from`, which no hook sees. Under
      ADR 0111 a hook could declare `parts.request.pact` and change the pact the answer was compared with.
      It cannot now. The bridge keeps nothing between the two calls.
    - A slot that a prepared request does not have is ignored. The pact-js facade's `requestFilter` always
      answers with `headers`, and would otherwise fail every gRPC interaction.
    - A send may answer with `output`, and the plugin's lines are the bridge's, no longer in the verdict.
      They are on the interaction's result, passed or failed, and in the report that `janus verify` and
      both SDKs print, before the mismatches. The engine removes control sequences from them: the
      protobuf plugin colours its lines whether or not they go to a terminal.
    - A token a filter adds is in no report. That took two fixes to ADR 0074's redaction. The engine
      ignored the `credential-members` of a kind only a declared component has, such as `grpc`. It also
      did not scrub the several mismatches one node can find, which are the ones reported (ADR 0110). The
      bridge declares the `authorization`, `proxy-authorization` and `cookie` metadata, and a failed
      prepare's or send's error is scrubbed too. Turning off any of the three fixes fails
      `engine/kernel/tests/plugin_transport.rs`.
    - The exit: the area calculator takes `--requires <name>=<value>` and refuses a call without it, quoting
      a wrong value back. `cli/tests/cli.rs` verifies against it with the real protobuf plugin, in CI's
      `verifier-diff` job. It passes with a script hook that adds the token, the plugin's lines compared
      whole, and fails without one. A wrong token the provider quotes is `[redacted]`.
    - Today's verifier takes a filter only from the Rust library, so S1.1's harness cannot run one. Its new
      fixtures, `plugins/grpc-area-calculator-header` and `-no-header`, hold `--header` to
      `pact_verifier_cli` 1.5.0, and all 30 verdicts of the 13 `plugins/` fixtures agree. The filter was
      checked once, by hand: a program outside the repository using `pact_verifier` 1.5.0 with a
      `call_non_http` that adds the token passes against the same provider, and fails without it. That
      filter is handed the same metadata names and `application/grpc` body. The TypeScript SDK's
      `requestFilter`, unchanged and declaring `metadata`, passes there too, run by hand as well.
    - Not done, on purpose: the plugin's colours are dropped, not turned into segments. A credential under
      a metadata name other than those three is not known to be one, as over HTTP.
- **S5.3 Content components that are not JSON** — **M**: `encode` seeing the shape (finding 12), and
  decode errors and degradations reaching the user as their own finding kind, not as "expected a
  value" (findings 13, 14). Member order moved to S1.20.
  *Done 2026-11-20* ([ADR 0101](decisions/0101-a-slot-that-cannot-be-decoded-fails-at-the-slot-a-decodes-losses-are-warnings-and-encode-is-given-the-shape.md)):
  - `content/encode` takes an optional `shape`, the slot's shape as declared, whenever the engine
    produced the document from one. The CSV component writes an empty document's header from it, so an
    `each-like` of `min: 0`'s empty variant is served as the header row and decodes back to `[]`.
  - A slot whose octets a component refuses has no document. No plan node whose value under test is read
    from it runs, and the innermost container holding every one of them fails once, at the slot's path,
    in the component's words (plan grammar §2.4). Nodes reading anything else still run, and so does
    `match:content-type`. An empty slot is absent, as before, so a 204 labelled JSON still passes.
  - A component that died decoding a reply (an error the binding synthesised) fails the variant as
    `component-failed`, naming `content/<type>` and the slot.
  - A verification warns, before the result, of each degradation a decode reported (`content-degraded`,
    located in the reply) and of a declared slot labelled with another type (`content-type-differs`),
    which is finding 13's answer: the declaration is a decode instruction, so the label is not a failure,
    but the reader of a size mismatch is told why.
  - Corpus: `shapes/undecodable-slot/` and `legacy/v3-undecodable-body-mismatch/`, and a case's
    `undecodable`. `engine/kernel/tests/decoding.rs` and `csv_component.rs` hold the rest.
  - Not done, on purpose: the consumer side does not report its own requests' degradations, `explain`
    does not print declared ones, and `matcher/apply`'s failures are still node errors. ADR 0101 says
    what evidence would change each.
- **S5.4 Plan fragments versus operator-level substitution** — decision, gate F, before any third
  party depends on either; with it, a fragment's access to octets (finding 22) and where action
  configuration lives in the grammar (finding 24, ADR 0022 decision 6's provisional mapping).
  *Done 2026-11-19* ([ADR 0100](decisions/0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md),
  superseding ADR 0022 decisions 1, 3, 4 and 6). Gate F fired on finding 21, which task 8.4 demonstrated:
  - Operator-level substitution. A `content-types` entry in the handshake may carry `substitutions`,
    from a value operator's name to one of the component's actions. In a slot that component decodes,
    the engine compiles the shape itself, every structure and every variant's pinning included, and
    emits the component's action where the operator's core one would be, with the same children. A
    slot with substitutions begins with an annotation saying so, which `explain` prints. Finding 21 is
    closed: `csv_component.rs`'s three-row variant now fails against a provider with one row.
  - Only value operators can be substituted, and a narrowed form takes its own operator's (a pinned
    `any-of` is an `equality`). The loader refuses a substitution of an action the component does not
    contribute, by a component with no `matcher`, or for a structure, a modifier or `content-type`, as
    `component-invalid`, and passes over an operator name it does not know.
  - Fragments are withdrawn: `content/compile` answers success or `compile-failed` and nothing more,
    `matcher/compile` is withdrawn, and `component/hello` no longer sends `plan-grammar-versions`. The
    schema members stay, deprecated. `grammar-skew` and `fragment-invalid` go with them.
  - Finding 24: an action is applied with the value under test and its further children's values as
    `config.arguments`, now normative. A substituted action gets its core action's arguments, and a
    component operator's action its members as one. Finding 22: decoding is not a plan step, and the
    plan grammar stops promising `json:parse`. Where a decode failure shows is S5.3's.
  - `third-party/janus-csv`'s 150-line fragment compiler is a five-entry table, `csv:equality` among
    them, and it now covers any structure a CSV body has. `engine/kernel/tests/substitutions.rs`
    replaces `fragments.rs`. The grammar-version rules still govern every plan document the engine
    reads (`plan/versions.rs`).
- **S5.5 Out-of-process components**, if the community wants them beyond the bridge — **S**. The loader
  and findings 18 and 20 moved to S5.2b (ADR 0106), which built them, transports included (ADR 0108).
  What is left is opening the `subprocess` binding to third parties: the author guide's section on it
  (how many instances to share a process, given ADR 0108 decision 4; the framing loop; the empty
  environment), a worked out-of-process transport, and the general-availability statement ADR 0104 left
  out.
- **S5.6 A multipart part reaches the registry's components** — **M**. The built-in multipart component
  decodes and encodes each part's body through the built-in JSON, XML, text and form components it holds
  itself, and any other part is bytes (ADR 0040 decision 3). Stage 1a needs nothing more, because today's
  verifier compares a part with its built-in matchers too. But a Janus contract cannot shape a part only
  a declared component reads, such as a protobuf part, and a declared component for `text/csv` or JSON is
  passed over for a part of that type. The content interface gains a way for a component to ask the
  engine to decode and encode embedded content through the registry: a host callback in the native
  binding, an import in the WASM world, and a request on the subprocess pipe (component-interfaces spec
  §9). The multipart document does not change.
  *Exit:* the worked CSV component (`third-party/janus-csv`) decodes a `text/csv` part of a multipart
  body into rows a contract shapes, in each binding; and an ADR supersedes ADR 0040 decision 3.
  *Done 2026-11-22* ([ADR 0103](decisions/0103-a-content-component-asks-for-embedded-content-in-its-answer-and-the-registry-decodes-it.md),
  superseding ADR 0040 decision 3):
  - Not the callback this item named. A component asks in its answer: a `content/decode` or
    `content/encode` result may carry `embedded`, the slots or documents of another type it needs, and the
    engine resolves each through the session's registry and repeats the request with the answers. The
    engine stays the only caller (spec §3.1), so a part of the asking component's own type does not
    re-enter an instance at work, and no binding changes: the WIT world is as it was, the subprocess pipe
    needs no reverse frame, and the native binding carries the same members. One round per request, and
    content more than eight levels deep is `embedding-too-deep`. An engine says it answers in its
    handshake's `capabilities` (`embedded-content`).
  - The registry, which is itself a content component, does the resolving, so every path that decodes or
    encodes a slot gets it. An embedded document is encoded with the part of the request's `shape` found
    at the pointer the component gives, so an empty CSV part is written as its header row.
  - The multipart component holds no component. It asks for every part whose type is not multipart, by
    its index, and reports an answer's degradations at the part's body. With only the built-ins
    registered, every document is what it was (`multipart_bodies.rs` still holds the legacy reader to it).
  - `csv_component.rs` is the exit: a mock serves a `text/csv` part the CSV component wrote from the
    part's shape, and a verification reads a provider's part as rows, failing at the column inside it. The
    multipart component is native and the CSV component WASM. `tests/embedded.rs` drives a WASM component
    that asks (`tests/fixtures/wrapping`), its payload answered by native JSON, by the WASM CSV component,
    and by itself, and encoded with its shape. The subprocess binding carries the same members, and is
    loaded by nothing until S5.5.
  - The schema's `required` sets cannot change within v1, so a question carries placeholders the engine
    does not read: `document: null`, `value: { content: null }`.
  - Not done, on purpose: substitutions reach the slot, not content embedded in it. That is S5.8.

- **S5.7 The subsumption check with a project's declared components** — **S**. Added 2026-11-12 by
  ADR 0087. `janus check` and `subsumption/check` load no declared component, so an operator a third
  party contributes, `csv:column` say, is opaque to the walk whatever comparability its handshake
  declares. `janus check --config` loads the components a project declares, as `janus explain --config`
  does (ADR 0050); the WASM loader reads each operator's `comparability` from the handshake and forwards
  `matcher/compare` over the component pipe; and `subsumption/check` takes `components`.
  *Exit:* `third-party/janus-csv` declares `csv:column` `exact` and implements `compare`, and
  `janus check --config` decides two contracts' `csv:column` nodes `yes` and `no` where, without
  `--config`, both are reviews.
  *Done 2026-11-20* ([ADR 0102](decisions/0102-a-check-loads-the-components-a-project-declares-and-compares-their-operators-as-their-handshakes-declare.md)):
  - `subsumption/check` and `broker/check-contracts` take `components`, loaded as a run loads them, and
    the walk compares with the scope's contributions. A contract's `requires` is not checked: a check
    runs nothing, and an operator nothing loaded is still a review.
  - The engine reads a declared component's comparability from its handshake, whatever the binding; an
    operator declared comparable with no action of its name, or by a component with no `matcher`, fails
    the load as `component-invalid`. The WASM binding forwards `matcher/compare` and `matcher/prefix`.
  - `janus check --config` reads a verifier configuration's `components`, through the function
    `explain --config` now shares.
  - `third-party/janus-csv` contributes `csv:column`, declared `exact`, whose `compare` decides two
    columns by type and answers `unknown` where the slot's content type would decide.

- **S5.8 Substitutions in embedded content** — **S**. Added 2026-11-22 by ADR 0103. A content
  component's substitutions (ADR 0100) apply in a slot whose declared type it decodes, so `integer` of a
  column in a `text/csv` body is `csv:integer`, but in a `text/csv` part of a multipart body it is the
  engine's `match:integer`, which CSV's text fails. The engine would need to know at compile time which
  part of a shape is decoded as which type, and a multipart shape says so only in a part's header
  example. An ADR decides whether a shape may declare an embedded document's type (a `content-type` on a
  part's `body`, read as `content-types` is read for a slot) and whether `content/compile` is asked for
  it. Wait for a contract that needs it: `regex` of a column does today what `integer` would.
  *Exit:* `integer` of a column in a CSV part compiles to `csv:integer` and verifies against a provider.

- **S5.9 Generators and variant dimensions from a declared component** — **M**. Added 2026-11-22 by
  ADR 0104. The specification has a matcher component contribute generators (`generator/generate`, spec
  §7.3) and an operator widen the variant space (`matcher/variant-space`, §7.4), and no engine asks a
  declared component for either: the WASM binding forwards neither, and `add-interaction` finds a
  generator only among the in-tree ones (ADR 0085). Until this is built, a handshake declaring
  `generators` or an operator's `variant-facet` fails to load. The binding forwards both; a shape's
  `generator` names a declared one as it names `pact:Uuid`; the engine checks a generated value against
  its shape and reports one it rejects as the component's error (§7.3); a contributed dimension set whose
  gates are not a forest is `interaction-invalid` (§7.4).
  *Exit:* a component written outside the core team generates a value a mock serves fresh and a contract
  records as its example, and contributes a dimension whose points are served as variants.
  Two things other documents give to this item are items of their own since 2026-12-01: a declared
  component's hooks (ADR 0108 decision 7) are S5.13, and the contract form of a pact plugin's generators
  (ADR 0115 decision 6, ADR 0116 decision 5) is S5.14, which builds on this one.
  *Built 2026-12-01* ([ADR 0119](decisions/0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md)):
  - Both out-of-process bindings forward `matcher/variant-space` and `generator/generate`, through the one
    client in `component::wire`. A handshake that could not be asked about what it declares is refused, and
    so are generators from a component named `pact`.
  - The scope's contributions answer every generator a contract's shapes name, in a mock's reply, in a
    message handed to its test and in a verifier's request. A declared one's value is checked against its
    node, pinned, in the shape's own form or its slot's decoded one. A rejected value is not used. A v1–v4
    pact's own generators are still the built-in ones.
  - The specification did not say what a contributed point does. Its `members` narrow the operator's own,
    and its `value` is produced. `shape/facets.rs` asks once for each node, checks the set (a forest of
    gates among the rules) and keeps it on the node, where the variant space, compiler and generator read
    it. Checking a generated value asks nothing more, and core dimensions that share an id are still
    accepted. `matcher/apply` did not change. A produced value that the narrowed operator does not admit is
    `component-failed`, and a recorded point no longer declared fails its variant.
  - `third-party/janus-csv` contributes `csv:reference` and `csv:flag`, and `janus-csv-js` does too, held to
    the same 14 cases. `csv_component.rs` serves, records and verifies both over the WASM binding.
  - The exit is not met. The core team wrote both components, so a component written outside it, from the
    author guide's new §6.4 and §6.5, is still to come.
- **S5.10 A component conformance corpus** — **M**. Added 2026-11-22 by ADR 0104. Spec §9.4 specifies a
  corpus of `(op, body)` cases with expected results, run through the native and WASM bindings, and
  `conformance-case.schema.json` is its format; no case exists, and nothing runs one. It is what a
  component author would run second, after the handshake, and what would hold the in-tree components to
  their documents rather than their Rust types. Cases for the built-in content components first (JSON,
  text, form, XML, multipart, embedded content included), run natively and through a serialising
  in-process binding; then a `janus component check <component.wasm> <cases>` that runs a corpus against
  a third party's component.
  *Exit:* every built-in content component passes its cases through both bindings in CI, and
  `janus component check` runs the CSV component's.
  *Done 2026-11-23* ([ADR 0105](decisions/0105-run-each-components-conformance-cases-through-every-binding-it-is-reached-by.md)):
  - The engine's half of the WASM binding moved into the kernel as `component::wire`: `PipeClient` writes
    and reads the content and matcher documents over any pipe, and `serve`/`serve_frame` are a native
    component's end. The serialising in-process binding is a `PipeClient` over `InProcess`, so a built-in
    is reached through frame bytes by the code that reaches every out-of-tree component.
  - `corpora/components/` holds 36 cases for `json`, `text`, `form`, `xml`, `multipart` and the HTTP
    component's matcher, `http`, each checked against the schema and run through both bindings by
    `tools/corpus`. A built-in with no cases fails it. They ship in `janus-spec.tar.gz`, with the
    component-interfaces schemas beside them.
  - `janus component check <component.wasm> <cases>...` loads a component as a run does and runs its cases
    through the WASM binding: exit 0, 1 for a failed case or a component that does not load, 2 for a case
    that cannot be read. `third-party/janus-csv/conformance/` is its 12 cases, which CI runs.
  - The schema's `Expected.error` requires only `code`, as it said, and `serialising` is a known binding.
  - Found by the corpus and fixed: `decode-failed` and `unsupported-content-type` were written with
    category `component`, not spec §11.1's `document`, and the HTTP matcher answered an unknown action
    with `operation-unsupported`, not `unknown-action`.
  - Not done, on purpose: a built-in has no handshake document to assert (S5.11, since done), generators and variant
    spaces have no cases until S5.9 forwards them, and `janus-ndjson`'s cases are its author's to write.
- **S5.11 In-tree components answer `component/hello`** — **S**. Added 2026-11-23 by ADR 0105. Spec §9.1
  says a built-in's handshake happens too, and that the engine has no privileged path to its capabilities.
  But a native embedding registers a built-in by name and interface alone (`InTree`), and what it
  contributes is the embedding's code (`register_matcher`'s action list, `register_content`'s order), so
  no conformance case can assert a built-in's handshake. Each built-in crate would answer
  `component/hello` with the document a WASM component answers, and the embedding would index it through
  the loader's own handshake checks (spec §2.4, §3.3).
  *Exit:* each built-in's `component/hello` is a case under `corpora/components/`, and `engine/hello`'s
  in-tree list is read from those handshakes.
  *Done 2026-12-03* ([ADR 0122](decisions/0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md)):
  - Each built-in answers `component/hello` through the native binding (`wire::serve`, from its crate's
    `hello()`), in a protocol version the engine offers. The built-ins are `json`, `xml`, `text`,
    `form`, `multipart`, `http` (transport and matcher, or matcher alone in `janus-engine.wasm`),
    `oauth2` and `pact`, which every engine registers itself. Each is version 1.0.0.
  - `Engine::register_component(NativeComponent)` replaces `with_components`, `declare_in_tree`,
    `register_content`, `register_matcher` and `register_hook_component`. It handshakes with the
    built-in and checks the answer with the loader's own checks, so a built-in's names, substitutions,
    comparabilities, generators and hook points are held to what a declared component's are.
  - The engine reads a built-in from its handshake alone: the content types it is asked about, its
    transport kinds and what each declares, its actions, its operators' comparability
    (`MatcherComponent::comparability` is gone), its generators (`pact`'s are found as any
    component's) and its hook points. A declared `pact` is `component-conflict`.
  - A `content-types` entry may be a structured syntax suffix, `application/*+json`. JSON declares
    `application/json`, `application/*+json` and `application/graphql`, so a subtype that only begins
    with `json` is no longer JSON's.
  - `engine/hello`'s `components.in-tree` lists each built-in's name, version and interfaces, pinned for
    `janus-engine` (`cli/tests/janus_engine.rs`) and for `janus-engine.wasm` (`engine_wasm.rs`).
  - `corpora/components/<name>/hello.json` asserts each built-in's whole handshake through both
    bindings, and `tools/corpus` fails a built-in with none. `pact` and `oauth2` have cases of their own.
- **S5.12 A native protobuf content component, and `janus derive` from a `.proto`** — **M**. Added
  2026-11-23 by ADR 0106, out of S5.2. A pact-plugins plugin cannot decode, so the bridge gives no
  protobuf document for a shape to describe. A WASM content component that decodes protobuf by a message
  type, read from descriptors a declaration grants it, gives a Janus contract protobuf bodies of its own.
  With it, S4.2's protobuf half: `janus derive` reads a `.proto` into a shape whose bodies that component
  decodes (ADR 0088 decision 8).
  *Exit:* a Janus contract with a protobuf body verifies against the protobuf example's provider, and
  `janus derive` writes the shape that checks it.
  *Done 2026-12-03* ([ADR 0123](decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)):
  - `components/protobuf` is the declared WASM component `protobuf`, for `application/protobuf`,
    `application/x-protobuf` and `application/vnd.google.protobuf`, the message named by the type's
    `message` parameter. It compiles the `.proto` files under its `fs` grants with `protox`, and decodes
    to the proto3 JSON mapping with `.proto` names, presence as the wire has it and 64-bit integers as
    numbers. It is released with the engine as `janus-protobuf.wasm`, and `release.yml` runs its
    conformance cases (`components/protobuf/conformance/`) on the file that ships.
  - `content/compile` may answer `schemas`. A contract records them in `content-schemas`, once each by
    digest (contract-file spec §5.7), and every later content call for the interaction's slots is given
    them, in the session, a mock and a verification, as the stored base64. So a provider's verifier reads
    with the consumer's descriptors and needs no `.proto`. A digest with no value, or the wrong one, is
    `contract-invalid`, and merging keeps the union.
  - A relative `fs` grant is resolved against the configuration file, as a `file` source is.
  - `janus derive <file.proto> --provider <name> --message <name>... [--import-path <dir>]...` writes a
    message entry per named message, selected by its metadata's `contentType`, reporting
    `cardinality-unstated` (or `-assumed`), `oneof-unexclusive` and `recursion-cut`. Building it changed
    two of the ADR's details: a nested `bytes` field is base64 text, and the entry declares no content
    type, which a provider shape has no member for.
  - `cli/tests/protobuf.rs` is the exit. A consumer session with the WASM component records both of
    `corpora/verifier/plugins/protobuf-message`'s messages from pact-plugins' `plugin.proto`, and
    `janus verify --config`, granting nothing, passes against that fixture's provider and fails at both
    fields against `-mismatch`. `janus derive plugin.proto` writes the shape `janus check` matches both
    interactions to, with seven findings. `engine/kernel/tests/content_schemas.rs` pins the recording
    with a stub component.
  - Publishing the component to an OCI registry, signed, is S5.16.
- **S5.13 Hooks from a declared component** — **M**. Added 2026-12-01, from ADR 0104 decision 3, which
  refuses them and gave them no item. The hook system runs a `run: { kind: component }` entry, but only
  against a component the embedding registers (`register_hook_component`, the built-in `oauth2`). A
  declared component that implements `hook` fails to load, over either binding. The WASM and subprocess
  bindings forward `hook/invoke`, through one client in `component::wire`, and a run's hooks find a
  declared component by its name. The engine applies only the changes that the component's handshake
  (`contributes.hook-points`) and the entry's `changes` both allow; today it reads only the entry's
  (component-interfaces spec §8.2, lifecycle-hooks spec §4.3). The call's deadline is the hook's. A
  configuration naming a component that does not implement `hook` is refused before the first exchange,
  as `hook-unavailable`. The author guide gets a section on hooks, and an ADR adds `hook/invoke` to what
  ADR 0104 calls generally available, for the WASM binding; the subprocess binding's is S5.5's.
  *Exit:* one hook, written as a WASM component and again as a subprocess one, signs a request that a
  provider refuses unsigned, and `janus verify --config` passes with either. A change its handshake does
  not declare is refused, though the entry lists it. Its conformance cases run through both bindings.
  *Done 2026-12-03* ([ADR 0121](decisions/0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md)):
  - Both out-of-process bindings forward `hook/invoke`, through `component::wire`'s `PipeClient`, and
    `wire::serve` answers it, so the conformance runner reaches a hook too. A handshake that implements
    `hook` and declares no `hook-points`, or the reverse, is `component-invalid`.
  - A `component` hook names a component `verification/verify` declares, or one the embedding registers
    with the hook points its handshake would declare (`oauth2`: `before-verification`, and
    `before-request` changing `parts.request.headers`). A registered one is in-tree, so a declaration
    cannot take its name.
  - An entry at a point its component does not declare is `hook-unavailable` before the run, naming the
    points it does. A change is applied only if the point permits it, the entry lists it and the
    handshake declares it; anything else is `hook-change-refused`, for every implementation.
  - A `hook/invoke` is bounded by the hook's deadline, not the declaration's, and one past it is
    `timed-out`.
  - The exit's hook is `third-party/janus-sign` (Rust, WASM) and `third-party/janus-sign-js` (JavaScript,
    subprocess), held to `third-party/janus-sign/conformance/`. `cli/tests/cli.rs` verifies with each
    against `tools/test-servers`' `SigningProvider`, and with an entry listing `parts.request.query`, which
    the handshake leaves out, the exchange fails as `hook-change-refused`.
  - The component author guide has a section on hook components, and `hook/invoke` over WASM is generally
    available.
- **S5.14 A pact plugin's generators in a contract** — **M**, after S5.9. Added 2026-12-01, from ADR 0115
  decision 6 and ADR 0116 decision 5, which leave it to S5.9. S5.9 is not enough: it fills one value, and
  a plugin has two kinds of generator. `janus upgrade` drops both with a `generator-dropped` finding, so
  the contract sends the recorded value where the pact sends a fresh one. A consumer session refuses a
  field-level one in what it serves, and records neither kind in a request.
  - A field-level generator (`generate-field`) fills one value, so the bridge contributes it as an S5.9
    generator and a shape names it. `generate-field` always asks in the provider's test mode. The bridge
    would take the mode from `context.side` (spec §7.3), so that a mock can fill one too.
  - A content generator (`generate-content`) fills a whole body from its generators and the plugin's
    configuration, which is not an S5.9 generator (ADR 0106 decision 4). A mock already fills its reply
    with one (ADR 0116), but the contract has nowhere to record it. An ADR decides the form, and whether
    it goes on the body's shape or beside the interaction's `plugins` (contract-file spec §7.1).

  *Exit:* `corpora/verifier/plugins/creditcard-request-generator` gives one verdict as a pact and as its
  upgraded contract, so its two entries leave the upgrade ledger. A new fixture, whose provider accepts
  only a body a content generator has just filled, does too. A consumer session serves a field-level
  generator's value fresh in each reply, and its contract records the example and names the generator.
  *Done 2026-12-03* ([ADR 0120](decisions/0120-a-plugins-generators-are-generators-its-bridge-contributes-on-the-shape-they-fill.md)):
  - The bridge contributes `generate-field` and `generate-content` as generators of the same names, and
    names each on its catalogue entry. It answers `generator/generate`, reading `generate-field`'s test
    mode from `context.side`.
  - A field-level generator is the generator on its value. A content generator is the generator on the
    body's `compare-contents` node, its pact half of the plugin configuration stored by digest as the
    operator's is. `janus upgrade` and a consumer session write both, and a bridge's values are not
    checked against their node.
  - A generator on a slot carried as octets fills the slot whole: `GenerateResult` keeps the answer's
    encoding, and `fresh::fill_octets` is the one path a verifier and a mock use. ADR 0116's `Fill` is
    gone, and a mock fills a plugin's body from its shape.
  - A verifier fills only the request. An interaction with a plugin's generator in any part needs the
    plugin, and a body generator under a content generator is no longer refused as a field-level one.
  - `creditcard-request-generator` left the upgrade ledger. `plugins/lines-request-generator` uses the Lua
    fixture plugin's `Uppercase` content generator, because the CSV plugin 0.1.0 leaves a body unchanged,
    and CI copies that plugin beside the pinned ones. `plugin_fields.rs` has a mock serve a credit-card
    number fresh in each reply and record the example.
- **S5.15 A transport over the WASM binding** — decision, then **M** if it is built. Added 2026-12-01,
  from ADR 0104 decision 3, which refuses one and gave it no item. The specification has every operation
  on every binding (§9), but the WASM loader binds no transport. A transport wants sockets and a
  long-lived server, which this binding suits least (§13), and the subprocess binding carries one already
  (S5.2b, ADR 0108). An ADR decides between two answers. One is to specify a transport as out of process
  only, an exception to §9. The other is to bind one, which must say how a `transport/poll-inbound` that
  waits shares an instance whose calls are serial with the `transport/stop` that ends it, what its
  deadline is, and which sockets `network: true` allows it. Wait for an author whose transport cannot be a
  subprocess; S5.5's worked example is the first evidence.
  *Exit:* an ADR. If it binds one, a WASM transport serves a mock and drives a provider, and is refused
  without its `network` grant; if not, the specification says a transport is out of process, and the
  refusal names the subprocess binding.
- **S5.16 The protobuf component in an OCI registry, signed** — **S**. Added 2026-12-03 by ADR 0123
  decision 1, which releases `janus-protobuf.wasm` as a file on the engine's release. A project then
  declares it as a `file` source with a digest, downloading it by hand. Pushing it from `release.yml` to
  the project's registry with `wkg`, signed keylessly by the workflow (ADR 0098, ADR 0099), lets a project
  declare it as an `oci` source with a `signature`, as a third party's component is. It needs a registry
  the project owns, and a release step that publishes there with a credential that ends with the run
  (ADR 0028 decision 8).
  *Exit:* a release pushes the component to the registry and signs it, and a declaration naming the
  reference, its digest and the workflow's identity loads it in a test against the published artifact.

**Done when** a protobuf plugin runs through either the bridge or a native component, and a second
content component exists written by someone outside the core team.

### Stage 6: Breadth — **XL**, ongoing

- **S6.1 More SDKs:** Go, Python, .NET, Rust, Ruby, PHP, and whatever else the community maintains.
  Each is generated bindings, an idiomatic layer written from the SDK specification, **both sides**
  (consumer and provider, S1.14), and the conformance suite, incubated here and graduated into its
  language's existing repository the way S2.9 did (ADR 0027). The regeneration trial (task 6.5) showed
  agents can carry a specification change into several SDKs under the suite's judgement. That is what
  makes this stage affordable for a small team, but it does not replace the suite.
  - **S6.1a Rust** — **L**, started 2026-12-15
    ([ADR 0124](decisions/0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md)).
    Today's Rust users have pact-reference's `pact_consumer` and `pact_verifier`. The SDK spawns
    `janus-engine` like the other two, and incubates in `sdks/rust/`, a workspace of its own, until it
    graduates into pact-reference.
    *Exit:* stage 6's for an SDK. Conformance passes on both sides, and `pact_consumer`'s and
    `pact_verifier`'s own example tests run on the facade.
    - **S6.1a1 Generated bindings** — **S**. `tools/bindings` renders Rust through `typify` as a
      library, with `prepare_for_rust` and an ordered map (ADR 0124 decision 3). `sdks/bindings.json`
      gives each set a `rust` module, and CI regenerates all three languages and fails on a diff.
      *Exit:* `cargo run -p pact_janus_bindings -- generate --only rust` writes `sdks/rust/src/generated/`,
      the crate builds, and a frame read from the engine round-trips through its generated type.
      *Done 2026-12-15* (ADR 0124):
      - `prepare_for_rust` drops `if`/`then`/`else`, on which typify panics (14 in `Shape`, 3 in `Frame`),
        and `pattern`, `format` and `default`, which would have brought in `regress` and `chrono` and
        filled in absent members. A panic in typify is the set's error, not the pipeline's.
      - Not foreseen: typify drops members a schema does not name, and `RecordedSelection` leaves its
        variants' `origin` to design 2.3's schema, so a contract lost it on a round trip. Every object that
        names its members and is not closed gets `additionalProperties: {}`, which typify keeps as a
        flattened `extra` map (decision 4).
      - `sdks/rust/tests/bindings.rs` reads every frame in the engine protocol's worked examples through its
        envelope type, the `engine/hello` bodies through `Hello` and `HelloResult`, and every contract in
        `corpora/contracts/` through `Contract`, and writes each back unchanged. CI's `sdk-tooling` job
        runs it, with clippy, on all three systems. The TypeScript and JVM bindings did not change.
    - **S6.1a2 The consumer side** — **M**. The embedding (the engine resolved and its digest checked,
      decision 1), the idiomatic layer written from `behavioural-spec.json` (`Janus`, interactions and
      messages, shapes, `execute` and `execute_async`, `finalise`), `STYLE.md`, `thinness.json` with
      budgets, and a conformance driver writing `target/conformance/rust.json`.
      *Exit:* every case that is not a facade's, a framework's or the provider side's passes in Rust.
      *Done 2026-12-15* (ADR 0125): 79 cases pass in Rust, and the checker compares its ten live
      contracts byte for byte with the TypeScript SDK's.
      - The core blocks, as libtest expects; `execute` catches a closure's panic, so an `assert!` fails
        its variant and the rest still run. A closure returns `()` or `Result<(), E: Display>`.
      - Not foreseen: the checker held every report to every case that is not a facade's or a
        framework's, so an SDK built a side at a time could not pass it. A report now names the
        primitives its SDK does not implement (`sdk.not-implemented`), and is not held to their cases;
        S6.1a3's exit is that the Rust SDK's list is empty.
      - Refusals the type system can make are compile errors, each a `compile_fail` doctest: `Content`
        outside a body, a `header_list` outside a header, a float as a header's value, a binding inside
        a parameter, and a `regex::Regex` as a pattern, whose flags its text does not carry. So a Rust
        subject's tests are compiled one by one in a scratch crate, and a test that does not compile
        fails with what the compiler said.
      - The engine's events go to `tracing` when the test installed a subscriber, under
        `pact_janus::engine` (ADR 0061). `tools/engine-pin` writes `sdks/rust/src/engine/pin.rs` with
        the TypeScript copy, and `release.yml` carries it. CI's `conformant` job checks `rust.json`
        from `sdk-tooling` on every system.
    - **S6.1a3 The provider side** — **M**. A `Verifier`, with state handlers and request filters as
      loopback `http` hooks (ADR 0055), message producers as `produce-message` hooks (ADR 0056), and a
      `ShapeRecorder` (ADR 0086). It decides how an async state handler runs on the SDK's loopback
      thread.
      *Exit:* the `provider` and `live` cases pass in Rust.
      *Done 2026-12-16* ([ADR 0126](decisions/0126-a-rust-verification-runs-on-a-thread-of-its-own-and-its-handlers-on-the-callers.md)):
      all 112 cases the Rust SDK runs pass, and its report's `not-implemented` list is empty.
      - The run is driven on a thread of its own, and each hook call the loopback endpoint receives is
        handed back to the caller, which runs the handler: `verify_async` on its task, so an async handler
        is awaited where the test's runtime is and a provider served on that runtime keeps answering;
        `verify` on its thread, parked while nothing is ready. Handlers need be neither `Send` nor
        `'static`, and `tests/provider.rs` verifies under `#[tokio::test]` with a provider on the test's
        runtime and a state handler that waits on its timer.
      - The endpoint is HTTP/1.1 on `std::net`, the loopback layer (171 code lines, budget 180). The
        idiomatic budget is raised to 3100 code lines (3059 used), near the JVM SDK's.
      - `Verifier::new` takes one `Source` and `MessageObservation::described` a description, so those
        two refusals are the types'. An operation is written on the consumer side's request builder, and a
        response may be any `http::Response` whose body is bytes.
      - Not foreseen: the harness keeps what a test prints from the test, so the driver reads
        `provider/report-printed`'s report from that case run in a process of its own. And libtest has no
        hook after a file's tests, so a recorder's default source is the running test, not its file.
    - **S6.1a4 Test-framework integration** — **S**. libtest has no tests registered at run time, so
      a variant runs inside the test that called `execute`, as under Jest from CommonJS. `framework`
      cases for `#[test]` and `#[tokio::test]`, each in a scratch crate run by `cargo test` (ADR 0078).
      *Exit:* the consumer suite, the suite whose contract is withheld, and the provider test pass in both.
      *Done 2026-12-16* ([ADR 0127](decisions/0127-a-rust-suite-is-a-test-files-shared-janus-finalised-when-its-process-exits.md)):
      the three cases pass under `libtest` and `tokio`, and the consumer suite's contract is the bytes
      the other SDKs write.
      - Not foreseen: libtest has no after-all hook, so a suite is a test file's tests sharing a `Janus`
        in a `static`, which `finalise_at_exit` finalises from an `atexit` hook after the last test; a
        withheld contract is written to standard error and ends the process with 101. Those two `libc`
        calls are the crate's only `unsafe`, in the thinness audit's new `integration` layer (37 code
        lines, budget 50). Under cargo-nextest each test is its own suite.
      - The tokio subject's two tests, started together, found that each could create a session of its
        own on a shared `Janus`; opening the engine, session and mock is now serialised.
      - The subjects serve their provider with axum and call the mock with ureq or reqwest, new
        dev-dependencies of the SDK, so they build offline from its lockfile.
    - **S6.1a5 Releasing it** — **S**. A `rust-sdk` knope package, tagged `rust-sdk/v<version>`
      (ADR 0060). It decides between files on a GitHub release and crates.io, whose trusted publishing
      needs no credential that outlives a run (ADR 0028 decision 8).
      *Exit:* a crate outside the repository depends on a released version and runs a consumer test
      against the pinned engine.
      *Done 2026-12-16* ([ADR 0128](decisions/0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)):
      `rust-sdk/v0.1.0` was released with engine 0.8.3, and after it was tagged `release-check` depended on
      it by the tag and recorded and verified a contract against the pinned engine 0.8.3.
      - Files on a GitHub release, not crates.io: a crates.io name is permanent, and the codename and the
        graduation into pact-reference would both leave it behind. Cargo cannot depend on a file by URL,
        so a user depends on the tag, `cargo add --dev pact_janus --git <repository> --tag
        rust-sdk/v<version>`; the release also carries `cargo package`'s `.crate`, attested.
      - `sdks/rust/release-check/` is the crate outside the repository. Before publishing it depends on the
        SDK by git at the commit to be tagged, on each operating system, with no engine named and an
        empty cache, and records a contract and verifies it; after, it does the same by the tag. It ran
        so against this repository before the change was merged, fetching the pinned engine 0.8.2.
      - The SDK's tests read `JANUS_ENGINE_RELEASE`, as the other SDKs' do, so a release's suite runs the
        pinned engine; it passes against 0.8.2. An engine release now runs the Rust SDK's suite against
        its new pin, and gives the Rust SDK a change file.
    - **S6.1a6 The compatibility facade** — **L**. `pact_consumer`'s `PactBuilder`, its patterns
      (`like!`, `each_like!`, `term!`, …) and its mock server API, ported as ADR 0070 ported pact-jvm's,
      submitting what they build as `add-pact-interaction` calls. Then `pact_verifier`'s provider API
      over the `Verifier`. Each primitive's verdict is a row in the migration notes, and every `kept`
      row is a `facade` case (ADR 0076), under a `pact-rust` facade in `conformance/facades.json`.
      *Exit:* S6.1a's.
      Split into four on 2026-12-16 ([ADR 0129](decisions/0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)
      decision 6), as S2.5 was:
      - **S6.1a6a pact_consumer's HTTP builders** — **M**. `PactBuilder` and `PactBuilderAsync`, the
        interaction, request and response builders, the patterns, and the mock server, as
        `pact_janus_consumer`, whose library is `pact_consumer`.
        *Exit:* pact_consumer's own HTTP tests run on it, and its `kept` rows are cases.
        *Done 2026-12-16* (ADR 0129):
        - The builders and patterns are pact_consumer's, ported from pact-reference at `e441f98c`, over
          pact_models, which the facade depends on; pact_matching, pact_mock_server and the plugin
          driver are not in its build. A suite moves by renaming its dependency.
        - A mock server is an engine session, its pact added as `add-pact-interaction` calls, and
          dropping it reports the test's verdict and merges the contract into `target/pacts`, or
          `PACT_OUTPUT_DIR`, as `<consumer>-<provider>.janus.json`.
        - Not foreseen: pact_models keeps a `json_pattern!`'s members, headers, query parameters and rules
          in hash maps, so the same test recorded different bytes on each run and a second run's merge
          was a `contract-conflict`. The facade sends them in name order, as pact_consumer's JSON wrote
          them.
        - pact_consumer's 9 HTTP tests (`sdks/rust/consumer/tests/tests.rs`) pass, changed only where
          they read back the pact, and its 26 doctests, and three `pact-rust` cases cover the section's
          20 `kept` rows. `object_matching!` with `each_key` converts with the values left open, and
          is `dropped`; given `each_value` too, one of the two rules was lost, until S1.39.
      - **S6.1a6b pact_consumer's messages** — **S**. `message_interaction`,
        `synchronous_message_interaction`, `new_v3_message` and the message iterators, a message handed
        to the test as S2.5c and S2.5b hand one. *Exit:* pact_consumer's `tests/messages.rs` runs on it.
        *Done 2026-12-16* ([ADR 0130](decisions/0130-hand-pact-consumers-messages-to-the-test-as-the-engine-serves-them.md)):
        - The message builders are pact_consumer's, ported without their plugin code. Each iterator is an
          engine session for its kind of message, and hands the test each message as `serve-variant`
          answers it, generated values filled. Dropping it reports each message's verdict and merges the
          contract. A message the test never took fails, where pact_consumer wrote it.
        - Not foreseen: the FFI's body calls put a message's type into its metadata, and pact_consumer's
          `json_body` does not, so the contract required a `contentType` that `janus upgrade` of
          pact_consumer's pact leaves optional. On a message, `with_binary_body`'s `content_type_header:
          false` now types the body without it, and the facade sends that.
        - Not foreseen: pact_consumer's two message tests describe an asynchronous and a synchronous
          message alike, which a contract's identity (contract-file spec §4.2) does not tell apart, so
          the second merge was a `contract-conflict`. The port renames one, and the identity stays.
        - Both of pact_consumer's message tests pass, and `facade/pact-rust-messages` covers the
          section's 5 `kept` rows. A synchronous message's metadata, which the FFI does not set, and its
          responses after the first are `dropped`.
      - **S6.1a6c pact_consumer's plugins** — **S**. `using_plugin`, `contents` with a plugin's content
        type, `PluginRule`, and a plugin transport's mock server, through `janus-plugin-bridge` as S5.2f's
        facades reach it. *Exit:* pact_consumer's gRPC test runs on it.
        *Done 2026-12-16* ([ADR 0131](decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)):
        - The facade loads no plugin. `using_plugin` names it in the pact, the session is given the bridge
          from `JANUS_PLUGIN_BRIDGE`, and each interaction's calls begin by naming the pact's plugins. A
          builder's `contents` or `contents_from` sets the contents up as no plugin would and carries what
          it was given to the calls, which send it as `interaction_contents` when the pact names a plugin.
          A catalogue entry starts the plugin's own mock once every interaction is armed on it.
        - Not foreseen: pact_consumer sets a plugin's contents up as neither the FFI nor pact-jvm does. It
          takes an HTTP part's contents by part name and types the body with the test's content type, keys
          the part's configuration without merging the contents, and keeps an asynchronous message's own.
          So `interaction_contents` takes `library: pact-rust`
          (`engine/kernel/src/legacy/builder/pact_rust.rs`), and the facade sends it.
        - The exit's test is pact-plugins' gRPC example, since pact_consumer's own protobuf test writes and
          reads back the built pact through pact_models. pact-plugins' CSV, gRPC, protobuf and creditcard
          Rust consumer examples run on the facade (`sdks/rust/plugin-tests`, in CI's `verifier-diff`
          job). Each contract is `janus upgrade` of the pact pact_consumer 1.4.11 wrote running the same
          test. The CSV example's post sends at least one row, as pact-jvm's does (`9c7cada`).
        - The plugin rows of `consumer-test-migration.md`'s pact_consumer section are `adapted`: the
          plugin is loaded by the engine when the mock starts, and `build()` has the contents no plugin set
          up.
      - **S6.1a6d pact_verifier's provider API** — **M**. `verify_provider_async`, `ProviderInfo`, its
        pact sources, filters and options, and `ProviderStateExecutor`, over the SDK's `Verifier`, as
        `pact_janus_verifier`, whose library is `pact_verifier`; its rows in `provider-test-migration.md`.
        *Exit:* pact_verifier's own provider examples run on it.
        *Done 2026-12-17* ([ADR 0132](decisions/0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md)):
        - pact_verifier's types are ported from pact-reference at `e441f98c` over pact_models, and a call
          is one run of the SDK's `Verifier`. Its executors are hooks: a `ProviderStateExecutor` is one
          loopback state handler for every state, an `HttpRequestProviderStateExecutor` is the
          `state-change-url` hook `janus verify -s` writes, and a `RequestFilterExecutor` is a request
          filter over the method, path, query and headers. Sources map one kind to a run, and a mismatch
          is the engine's, with no expected and actual interaction.
        - Not foreseen: pact_verifier's `follow_redirects: false`, which its tests use, had no counterpart,
          since the engine's HTTP client always followed. The HTTP client options take `follow-redirects`
          (component-interfaces spec §5.6).
        - Not foreseen: two bugs in the engine's broker client, which pact_verifier's tests found. A
          message's published mismatches were under `$$.message.body`. A broker refusal whose body is
          only its messages, as an array or a string, lost them (pact_verifier's issue #351). Both are
          fixed in `engine/broker-client`.
        - pact_verifier's 14 tests (`sdks/rust/verifier/tests/tests.rs`) pass. They are changed where they
          pinned what is now the engine's: the broker requests, the result's publisher, and the
          mismatches' order. `facade/pact-rust-verify-provider` and `facade/pact-rust-verify-broker`
          cover the section's 11 `kept` rows. `run_last_failed_only`, a filter by interaction ID or
          key, and pact_verifier's broker client functions are refused or not provided, and are
          `dropped`.
    - **S6.1a7 A linked embedding** — **M**, only if users ask: the kernel linked in-process behind
      decision 1's trait, as a cargo feature. Its tripwire is ADR 0124's.
  - **S6.1b Ruby** — **L**, started 2026-12-22
    ([ADR 0139](decisions/0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md)).
    Added 2026-12-18 by the Drift team's feedback
    ([`feedback/drift-pact-8291.md`](feedback/drift-pact-8291.md), item 1): PactFlow is a Ruby
    application, so its consumer test of Drift's bundle stands in a TypeScript reader for the Ruby one
    (`DriftResultParser`) the contract is meant to hold. The SDK spawns `janus-engine` as the other three
    do, and incubates in `sdks/ruby/` until it graduates into pact-ruby. Split into S6.1a's parts when it
    started.
    *Exit:* stage 6's for an SDK: conformance passes on both sides, pact-ruby's example suites run on the
    facade, and a Ruby consumer test of a multipart message exercises a reader as PactFlow's would.
    - **S6.1b1 Generated bindings** — **S**. What generates them (ADR 0139), and the gem's skeleton.
      *Exit:* `cargo run -p pact_janus_bindings -- generate --only ruby` writes
      `sdks/ruby/lib/pact_janus/generated/`, and every worked example and corpus contract is read whole.
      *Done 2026-12-22* (ADR 0139):
      - `tools/bindings` renders Ruby itself (`src/ruby.rs`): a class per type, a view over the Hash
        `JSON.parse` returned, so a document read and written back is unchanged. quicktype cannot read
        the `protocol` set, and dropped or added members in every corpus contract. The gem depends on no
        other.
      - `spec/bindings_spec.rb` builds each document again from its readers' answers, since a view compared
        with its own Hash proves nothing. CI's `sdk-tooling` job runs it, with RuboCop, on Ruby 3.2 (Linux)
        and 3.4 (macOS, Windows). The other three languages' bindings did not change.
    - **S6.1b2 The consumer side** — **M**. The embedding (the engine resolved and its digest checked), the
      idiomatic layer written from `behavioural-spec.json` (`Janus`, interactions, messages and shapes,
      `execute` with a block, `finalise`), `STYLE.md`, and a conformance driver writing
      `target/conformance/ruby.json`. `tools/engine-pin` writes a Ruby copy of the pin, which `release.yml`
      carries. `thinness.json` needs the audit to read `#` comments, since its scanner knows only C's.
      *Exit:* every case that is not a facade's, a framework's or the provider side's passes in Ruby, and a
      consumer test of a multipart message hands its bytes to a reader.
      *Done 2026-12-22*:
      - 81 cases pass on Ruby 3.2 and 3.4, and the 11 contracts the live ones write are the other SDKs', byte
        for byte. The report names the provider side's nine primitives as not implemented (ADR 0125).
      - `sdks/ruby/STYLE.md` says how each primitive is spelled. The gem still depends on no other: `open-uri`
        fetches the engine, and a test's `Logger` gets its log.
      - `execute` rescues `Exception`, since RSpec's and Minitest's assertions are not `StandardError`s, but for
        the process ending and a `Timeout` around it.
      - A Ruby subject is an RSpec file, since the facade S6.1b6 ports is RSpec's.
      - `spec/janus_spec.rb` hands a multipart message's octets to Rack's parser, as PactFlow's reader would
        have them.
      - It found S1.45: the engine answers a frame it cannot read with no id, and the TypeScript and Rust SDKs wait for one.
    - **S6.1b3 The provider side** — **M**. A `Verifier` with state handlers, request filters and message
      producers as loopback hooks (ADR 0055, ADR 0056), and a `ShapeRecorder` (ADR 0086).
      *Exit:* the `provider` and `live` cases pass, and the report's `not-implemented` list is empty.
      *Done 2026-12-22*:
      - All 114 cases pass on Ruby 3.2 and 3.4: the 33 more are the provider side's, live ones included.
      - Handlers are blocks that run on the test's thread, as ADR 0126 decided for Rust, so a Rails test's
        transaction, stubs and thread-locals reach them. Its loopback endpoint is on `TCPServer`, since Ruby
        ships no HTTP server.
      - A block returns whatever its last line does. A request filter that returns anything but the request
        fails and says why, and a `return` in a handler, which would pass the test unverified, is an error.
      - A recorder reads what `Net::HTTP`, Rack, Rails and Faraday answer. Its `source` is given
        (`__FILE__`), never guessed, until S6.1b4 has a framework to ask.
    - **S6.1b4 Test-framework integration** — **S**. RSpec, a variant as an example of its own, and Minitest,
      as `framework` cases (ADR 0078). RSpec's `aggregate_failures`, which a suite may turn on for every
      example, holds a failed expectation until the example ends, so S6.1b2's `execute` reports the variant as
      passed and the contract is written: the integration must have it raise inside the block.
      The same holds in S6.1b3's handlers: a failed expectation in one is not the handler's failure there.
      A shape recorder shared by a file's examples is named after the file and finished after them.
      *Exit:* the three framework cases pass in both, and a variant that fails under `aggregate_failures`
      withholds the contract.
      *Done 2026-12-22* (ADR 0140):
      - `pact_janus/rspec` and `pact_janus/minitest` give a suite `use_janus`, `each_variant` and
        `use_shape_recorder`. The three cases pass in both, and so does `framework/test-per-variant`.
      - A block's failed expectations are raised when it ends, in `execute` and in a provider's handlers, whether
        or not the suite requires the integration.
      - Minitest says when a run has ended and not when a class has, so its suites are finalised after the run.
      - Rails' parallel tests fork: each worker finalises its part, and a contract withheld in one fails the run.
        A class that uses `each_variant` cannot be forked, since that starts the engine as the file loads.
      - A trial with Rails found that a class including `PactJanus::Shapes` broke Minitest, whose runner calls
        `time` on a test. A `time` with no argument is now Minitest's, and `boolean` rspec-mocks'.
    - **S6.1b5 Releasing it** — **S**. A `ruby-sdk` knope package, tagged `ruby-sdk/v<version>` (ADR 0060),
      its `.gem` a file on the release, depended on by Bundler through the tag, and never RubyGems until it
      graduates. *Exit:* a bundle outside the repository depends on a released version and runs a consumer
      and a provider test against the pinned engine.
      *Built 2026-12-22* ([ADR 0141](decisions/0141-release-the-ruby-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)):
      *done* the same day, when `ruby-sdk/v0.1.0` was released and `release-check` had depended on it by its tag,
      on Ruby 3.2 and 3.4 with an empty cache, and run against the engine it pins, 0.9.1.
      - `sdks/ruby/release-check/` ran here on Ruby 3.2 and 3.4, with no engine named and an empty cache, from
        this repository at a commit and from the `.gem`, and fetched the pinned engine 0.9.0.
      - Bundler needs a `glob:` for a gemspec two directories down, and checks the whole repository out, so CI
        now holds every path to 150 characters, for Windows.
      - knope applies only the last of two patterns for one file, so one pattern moves both of `Gemfile.lock`'s
        lines. Two would have prepared a release whose CI could not install its gems.
      - CI's first run of the SDK on Windows stopped at RuboCop, whose line endings are the system's by default.
      - The guide has every example in Ruby, and the SDK a README.
    - **S6.1b6 The compatibility facade** — **L**, split when it started, 2026-12-22, by
      [ADR 0142](decisions/0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md).
      The `pact` gem has two APIs: 1.x's own (`Pact.service_consumer`, `has_pact_with`, `Pact.like`,
      verification over Rake), and 2.x's, for RSpec over `pact_ffi` (2.0, 2026-03-18). 2.x's builders make the
      calls `add-pact-interaction` takes (ADR 0066), so it is ported first. Each primitive is a row in the
      migration notes, and each `kept` row a `facade` case.
      *Exit:* S6.1b's.
      - **S6.1b6a HTTP consumer tests** — **M**. `has_http_pact_between`, the interaction builder, every matcher
        and generator, and the gem `pact_janus_facade`, released with the SDK. *Exit:* the gem's own HTTP
        consumer tests run on the facade, and each contract is what `janus upgrade` writes from the gem's pact,
        apart from the rows that say otherwise.
        *Built 2026-12-22* (ADR 0142):
        - A suite moves by its `Gemfile` alone. The gem's specs of its matchers, generators and builder, its
          test app's HTTP test and its zoo example's run on it (`sdks/ruby/facade/spec`), one line of one
          changed.
        - 54 probe tests ran on the gem and on the facade at V2, V3 and V4. The gem did otherwise than its
          tests said in six places (a matcher as a path, a list as a body, a body that is not JSON, a generator
          in a matcher, a failed test's interactions, a new example each run). The facade does what the test
          says, and each is an `adapted` row.
        - Four `facade` cases cover the section's 29 `kept` rows.
      - **S6.1b6b Messages** — **S**. `has_message_pact_between`, its builder, JSON contents, metadata and
        headers, over `serve-variant` as pact_consumer's are (ADR 0130). *Exit:* the gem's message and Kafka
        consumer tests run on the facade.
        *Built 2026-12-22*, but for the Kafka test's protobuf context, which needs a plugin and is S6.1b6c's:
        - The gem's message test, its Kafka test's JSON context and its builder's specs run on the facade, with
          what needs a plugin skipped by a tag naming S6.1b6c.
        - 29 probe tests ran on the gem and on the facade. The gem did otherwise than its tests said in four
          places: it kept only the last provider state, wrote a state's parameters as text with the message's
          `contentType` added, recorded a list as `{}`, and handed a test metadata that is not text as an empty
          string. The facade does what the test says, by ADR 0142 decision 5: three `adapted` rows.
        - One `facade` case covers the section's eight `kept` rows about messages.
        - Two runs' contracts differed in the order of a message's metadata, which `pact_models` keeps in a hash
          map, for every facade and for `janus upgrade`. The engine now records it by name.
      - **S6.1b6c Plugins and gRPC** — **M**. `has_grpc_pact_between`, `has_plugin_http_pact_between` and the
        two plugin message kinds, through `janus-plugin-bridge`, and a message's `with_proto_class` and
        `with_plugin`. *Exit:* the gem's plugin consumer tests run on the facade against the real plugins, with
        the contexts S6.1b6b skipped.
        *Built 2026-12-22* (ADR 0142, with ADR 0116 and ADR 0117):
        - The gem's gRPC, MATT and protobuf tests and its Kafka test run on the facade, unchanged, against the
          pinned plugins (`sdks/ruby/plugin-tests`, a bundle of its own, in CI's `verifier-diff` job). Its avro
          test skips, as it does in the gem's own suite where that plugin is not installed. The four builders'
          specs run with the facade's others, with no plugin.
        - Each of the six contracts is what `janus upgrade` writes from the gem's pact, but for a description
          where the test gave none. The seventh, an asynchronous message's, is not: the gem never asked the
          plugin, and recorded the text of what the test wrote.
        - 38 probe tests ran on the gem and on the facade. The gem also left out a plugin HTTP interaction's
          status, query and headers, kept only the last state, and raised `undefined method 'matched?' for nil`
          for whatever stopped a mock from starting. The facade does what the test says, and names what failed.
          Every row is `adapted`, so no `facade` case is needed.
        - It found S1.46.
      - **S6.1b6d The provider side** — **M**. `http_pact_provider`, `message_pact_provider`,
        `mixed_pact_provider`, `grpc_pact_provider`, `provider_state`, `handle_message`, `Pact.configure`, its
        environment variables, and the `pact:verify` Rake task, over the SDK's `Verifier`. The gem's provider
        side takes the type of a message a handler returns as text from its state's `contentType` parameter,
        which the facade's contracts do not have, so it must come from elsewhere. *Exit:* the gem's provider
        specs verify their pacts on the facade.
        *Built 2026-12-23* (ADR 0143):
        - The gem's five provider tests run on the facade by `rake pact:verify`, with its Rails test app
          (`sdks/ruby/plugin-tests`), against the pacts the gem writes and against the contracts the facade
          records. One skips, as it does in the gem's own suite. One is changed: it named a provider whose pact
          its filter admits nothing of, so it had verified nothing.
        - The type comes from the engine: a hook's context says what type a message is expected to be, of a pact
          and of a contract.
        - 34 probe suites ran on the gem and on the facade. The facade fails two that the gem passed, both of
          which had verified nothing: a filter that admits no interaction, and a message with no handler.
        - Three `facade` cases cover the section's 22 `kept` rows.
        - The SDK's `VerificationFailedError` now says why a run ended before it verified anything.
        - It found S1.47 and S1.48.
      - **S6.1b6e The 1.x API** — **L**, to be scoped with a pilot suite in hand. 1.67.5 alone has 3.3 million
        downloads to all of 2.x's 260,000, so most Ruby suites are written with it. It calls no FFI, so nothing
        above carries over but the engine session. ADR 0142's tripwire puts it before S6.1b6b if a suite's
        owner asks.
- **S6.2 Message brokers for consumer-side message interactions**, as components: delivering an
  emissive interaction's message through a real broker rather than to the test. The contract form,
  `upgrade` and verification of a contract's messages moved to S2.12; the provider side landed in
  S1.7.
- **S6.3 gRPC and other transports** as components.
- **S6.4 The RFC's fourth migration step:** today's FFI and pact-jvm cores go into maintenance mode as
  each language's MkII SDK passes conformance on both sides. The timeline is the community's (§7).
- **S6.5 Text in charsets other than UTF-8**, in the built-in `text` component. It reads and writes
  every body as UTF-8 whatever its `charset` says (ADR 0036 decision 1), which is today's verifier's
  behaviour and so stage 1a's. A body in another charset fails to decode. Worse, a consumer mock
  serving `text/plain; charset=utf-16` sends UTF-8 bytes under that label. The component decodes
  and encodes by the `charset` parameter, using the WHATWG encoding labels (`encoding_rs`), and
  refuses a charset it does not know rather than mislabel the body. A v1–v4 pact whose body names no
  charset is still read as UTF-8, so S1.1's verdicts do not move. In practice this is Windows-1252
  and Latin-1 from older stacks more than UTF-16. It supersedes ADR 0036's rejected alternative
  "Decode `charset`s other than UTF-8".
- **S6.6 A test per interaction in provider tests, where the framework can** — **M**. Added 2026-11-12
  as S3.7, asked for by a community member, and moved here the same day: stage 3's exit does not need
  it, and stage 4 should not wait on it. S3.5 made each variant a consumer test in every framework that
  registers tests dynamically. On the provider side only JUnit 5 has the same: `JanusProviderExtension`'s
  `@TestFactory` returns one dynamic test per interaction result of one run (S1.15). The native
  `Verifier` under Vitest, Jest and Spock is one test for the whole run, whose failure lists the failed
  interactions and whose report (ADR 0059) names the rest, so a CI dashboard shows one failing test
  where a pact has twenty interactions.
  - Each framework spells it the way S3.5 does: Spock as a `where:` block over the run's results,
    Vitest and Jest as ES modules as a call at a file's top level that registers a test per result.
    Jest from CommonJS cannot register a test after an `await`, so it keeps one test, as it keeps
    `execute`. Each test is named as the JVM's are: the consumer, the interaction's description, and
    the variant when it is not the base one. A last test fails a run that failed outright, and is
    skipped for a filtered one.
  - First, an ADR decides when the run happens. A file's top level runs before `beforeAll`, and the
    provider is usually started there. The options are to run at the top level and leave starting the
    provider to the test file, or to register the tests first from the interactions the pacts record,
    run once in `beforeAll` and have each test await its own result. The second needs the engine to
    list a run's interactions and variants before it verifies them, which no operation does yet, and a
    broker source decides them only when it fetches. Spock evaluates `where:` after `setupSpec`, so it
    does not have the problem.
  - pact-js's `Verifier` in `pact-janus/verifier` is a facade and stays one promise, as pact-js's is.
  - In the behavioural specification first, under `verification`. `framework/provider-test-per-interaction`
    replaces `provider-extension-test-per-interaction` and runs in JUnit 5, Spock, Vitest and Jest as ES
    modules.
  *Exit:* a provider suite with a failing interaction reports that interaction, and only that one, as
  a failed test in each of those four frameworks.

- **S6.7 Recording adapters for provider test frameworks** — **S** per framework. Added 2026-11-12 by
  ADR 0086, which has a recorder take a response as status, headers and body octets, or as the standard
  client returns one, and the test name its operation. An adapter reads a framework's own test response
  (Spring's `MvcResult`, supertest's, Ktor's) and, where the framework knows it, the route that answered
  (Spring's best-matching pattern, Express's `req.route.path`), so the test need not write the template.
  An adapter fills in what the test would have written, and changes nothing the engine records.
  *Exit:* per framework, a test that records through the adapter writes the shape the same test
  writing its operation and response by hand writes, byte for byte.
- **S6.8 Recording a provider shape during verification** (`observed`, design 2.8 §2.3) — **M**. Added
  2026-11-12 by ADR 0086 decision 9, for when someone asks for it. A `verification/verify` option hands
  each answer the run scored to a recorder, keyed by the contract's identity, so the entry needs no
  selector. It sees only what consumers asked for, which is why S4.1 records from the provider's own
  tests first.
  *Exit:* `janus verify` with the option writes a shape with provenance `observed` that `janus check`
  matches by description to every contract the run verified.
- **S6.9 Avro bodies, and AsyncAPI payloads in Avro** — **M**. Added 2026-11-13, out of S4.8 to keep
  its scope down: protobuf (S5.12) proves the importer and the walk handle a format that is not JSON, and
  Avro follows the same path. A content component for Avro decodes a body into a document by its
  schema, whose source it has to be told: the AsyncAPI document's, or a schema registry's (a Kafka
  message carries the registry's id ahead of the octets). S4.8's importer then maps an Avro
  `schemaFormat` payload as it maps a protobuf one. A v1–v4 pact written with today's Avro plugin may
  reach the engine through S5.2's bridge first.
  *Exit:* an AsyncAPI document whose payload is Avro imports into a shape that `janus check` decides
  against a message contract with an Avro body.
- **S6.10 A Janus contract's page in the broker** (broker notes §7.3, §10 row 10) — **S**, a pair in
  both brokers like S4.3's rows, behind the `janus` feature. Added 2026-11-15 by S4.3a, which found
  row 10 in no item. Today a contract renders as raw JSON under "this content could not be rendered as
  a pact" (Ruby's `api/renderers/html_pact_renderer.rb`, the port's `pacts/html.rs`). That is an
  honest degradation, and the least urgent of the notes' views. The page would render each
  interaction's shapes and exercised variants with the engine's own display text, through the
  embedding ADR 0092 decides on, so a broker writes no prose of its own (notes §7).
  *Exit:* with the feature on, both brokers render a Janus contract's interactions from the engine's
  text, and with it off they render it as they do today.
- **S6.11 A multipart arrival is split at its own boundary** — **S**. Added 2026-12-18 by the Drift
  team's feedback ([`feedback/drift-pact-8291.md`](feedback/drift-pact-8291.md), item 11), the first
  Janus contract written outside this repository. A contract whose multipart type names a boundary
  refused every arrival with another, a consumer's own HTTP client's included, and said only
  `incomplete multipart stream`. The multipart component splits a slot at the boundary its label names,
  else at the declared one, and a body that does not split says which boundary it was split at and which
  its first delimiter names
  ([ADR 0133](decisions/0133-split-a-multipart-arrival-at-the-boundary-it-is-labelled-with.md)).
  *Exit:* a message recorded with one boundary verifies against a producer that labels another, and a
  mock whose contract names one serves a client that draws its own. Done.
- **S6.12 An absent value is one mismatch** — **S**. Added 2026-12-18 by the same feedback, item 12. A
  part left out of a multipart message gave one mismatch for every node of its shape, about 25 lines of
  report saying one thing. An error whose value under test is absent at or under the path where another
  found it absent is folded into that one, which counts them as `folded`, and the report says so in
  one line; the executed plan keeps every error
  ([ADR 0134](decisions/0134-report-an-absent-value-once-whatever-its-shape-checks-under-it.md)).
  *Exit:* a message with a part left out fails with one mismatch, one line of the report. Done.
- **S6.13 YAML bodies** — **S**. Added 2026-12-18 by the same feedback, item 2: Drift's bundle carries
  its test cases as `application/vnd.smartbear.drift.testcase+yaml` parts, which reach the engine as
  bytes, so a consumer can pin their type, file name and a marker, and nothing in them. A content
  component reads YAML into the document model and writes it back. An ADR decides first:
  - Built in, beside JSON and XML, or shipped and declared, as protobuf is (ADR 0123). YAML is common
    (OpenAPI, Kubernetes, CI files) and its parser is small and builds for `wasm32-wasip2`, which argues
    for built in; it would claim `application/yaml` (RFC 9512), `application/x-yaml`, `text/yaml` and
    `*/*+yaml` (S5.11), registered before `text`.
  - What a YAML document is in the model: the core schema's scalars, a number's kind read from how it
    is written (ADR 0072), anchors and aliases resolved, mapping keys kept in order (ADR 0037). A key that
    is not a scalar, a tag the core schema does not know, and a stream of several documents each have to
    be refused, degraded (ADR 0101) or given a reading. Comments are not part of the document.
  - `janus upgrade` leaves a v1–v4 YAML body as it is: today's verifier compares it as text.
  *Exit:* the multipart message of `live/multipart-message` with a YAML part, whose members a shape
  describes and a verifier checks, in every SDK. Done
  ([ADR 0136](decisions/0136-read-yaml-bodies-through-a-built-in-yaml-component-by-the-core-schema.md)):
  - `engine/component-yaml` is the built-in `yaml` component, over `saphyr-parser`'s events. A body is one
    document read by YAML 1.2's core schema. Several documents, a key that is not a scalar and a repeated key
    are refused; an unknown tag, `.inf` and a merge key are read with a degradation.
  - `live/yaml-part` passes in every SDK, and `engine/kernel/tests/yaml_bodies.rs` verifies such a message:
    a wrong member fails at `$.message.body.testcase[0].body.retries`.
  - Not foreseen by the item: a pact's reply is decoded through the same components, so the component alone
    failed every v1–v4 YAML pact. A pact's replies are now read as today's verifier compares them, whatever
    component claims their type, and `janus upgrade` declares a YAML body as `text/plain`.
  - It is breaking for a contract that described a YAML body or part as text, and for a project that
    declares a component named `yaml`.
  - S1.1's new `bodies/yaml` and `bodies/yaml-part` fixtures found S1.42, and what a converted part loses is
    S6.15.
- **S6.14 A consumer's shape from a JSON Schema** — **M**. Added 2026-12-18 by the same feedback, item 2:
  Drift's test cases have a JSON Schema (`drift.testcases.v1.schema.json`), and its consumer would hold a
  part to it rather than write the schema again as shapes. `janus derive` already maps JSON Schema to
  shapes for OpenAPI and AsyncAPI (`cli/src/derive/schema.rs`, ADR 0088 decision 5), but in the CLI,
  which an SDK cannot reach. The mapping moves into the engine behind an operation, and the behavioural
  specification gains a primitive that names a schema where a shape goes, which the engine expands when
  the interaction is added, reporting what the mapping loses as `derive` does. An ADR decides whether the
  contract records the expanded shape or the schema too, and how a `$ref` outside the document is found.
  *Exit:* Drift's testcase part is described by its schema in a consumer test, and a test case that
  breaks the schema fails verification at the member that breaks it.
- **S6.15 A part read as a type its contract declares** — **S**, found by S6.13. A contract's `content-types`
  names whole slots, so a multipart part is always read by its own label. A v1–v4 pact's YAML part, which
  today's verifier compares as text, therefore converts to `any`, with nothing asserted about its body
  (ADR 0136 decision 5), and a native contract cannot read a mislabelled part as what it is. A declaration
  that reaches inside a slot (contract-file spec §5.5) and an embedded decode that is told where in the
  document it is (component-interfaces spec §6.6) would say it. An ADR decides the form.
  *Exit:* `bodies/yaml-part`'s entries leave the upgrade's ledger.

**Done when** it never is. Each SDK has its own exit: conformance passing, and the old SDK's example
suites, consumer and provider, running on its compatibility facade.

### Stage A: The AI-assisted layer — **M**, optional, after stage 3

The RFC's optional layer, which the prototype designed and did not build
([design notes](prototype/ai-layer-design-notes.md), task 2.10). The notes found the deterministic design needs
no new protocol operation, event kind or hook kind for either capability, so this stage is additive
and can be skipped without anything above it noticing.

- **SA.1 Mismatch diagnosis** over `explain --executed` output: a summariser, its prompt and its
  evaluation, which the notes deferred.
- **SA.2 Agentic verification**: the orchestration loop behind `exec`/`http` hooks that stand up a
  provider and satisfy states, with its retry policy.
- **SA.3 The security review** the notes defer: an agent with provider control-plane access crosses the
  boundary human-written state-change scripts already cross, and that trust model is reviewed, not
  assumed, before either capability is shipped.

### Cross-cutting: security

The prototype's one security line is "credential redaction reviewed for production". A verifier that
runs in CI with broker credentials, executes scripts from a repository's configuration and loads
third-party code needs more than that. Each item is owned by a stage; together they are the threat
model, written down as it is built.

| Item | Stage | What it covers |
|---|---|---|
| **X.1 The subprocess binary's provenance** | S0.4 | How an SDK resolves `janus-engine`: pinned version, verified checksum, the `JANUS_ENGINE` override logged, never a bare `PATH` lookup |
| **X.2 The scripted-hook sandbox** | S1.9 | QuickJS runs scripts a repository's `verifier.janus.yaml` names (ADR 0015). The hook context is the script's whole capability surface; memory, time and recursion limits are enforced, and that claim has a test |
| **X.3 Credentials** | S1.3, S1.9, S1.27 | Broker, OAuth2 and registry credentials come from the loader's resolved configuration, never the run's environment (finding 16's exception closed, S1.27), and the redaction rules cover every report they could reach |
| **X.4 Secrets in recorded artifacts** | S2.8 | Contracts, executed plans and hook reports |
| **X.5 Component sandboxing** | S5.1, S5.5 | The WASM grants (`fs`, `network`, `env`) enforced in process; out of process, `fs` and `network` are unenforceable (finding 19) and the specification says so to the user |
| **X.6 Component supply chain** | S5.1 | Signed artifacts, verified at pull and at load; the digest recorded in the run (finding 15) |
| **X.7 The agentic boundary** | SA.3 | As above |

### Cross-cutting: documentation

Each stage exit includes its user documentation on the Pact documentation site: stage 1a's is S1.13's
table and the hook migration notes; 1b's the per-language provider migration guides; stage 2's the
facade classification and the consumer migration guide; stage 3's the DSL reference; stage 5's the
component author's guide, which `third-party/janus-csv`'s report is the first draft of.

### Not staged

Named so their absence reads as a decision. The RFC's future possibilities: semantic contract diffing,
property-based provider fuzzing, a fully provider-driven workflow, a consumer-side runtime guard,
runtime drift observation, centrally executed verification, stateful interaction sequences, and a WASM
engine that runs tests through a host-provided transport (gate W is the other route). Each is a
proposal for after stage 6, or an ADR if evidence from a stage argues for it sooner.

## 4. Reassessment gates

Some decisions were left open on purpose. Each has a trigger, and something to do when it fires.
Several can change the stages above, which is why they are written down here rather than left in the
ADRs.

| Gate | Trigger | What to do | What it can change |
|---|---|---|---|
| **W: the WASM embedding** (ADR 0023) | `wasm32-wasip3` becomes a supported Rust target (it is being promoted to tier 2), and wasmtime plus one SDK-relevant host (jco for Node, or a JVM runtime) run p3 components | Re-run task 9.1's WASM scenarios, including a served mock and a driven verification. A served mock needs an embedding that provides `background` there: WASI threads if they have arrived, else a driver that runs the exchange step from async tasks (ADR 0062 decision 7). Check `wasi:http`'s p3 server story too | If it works, WASM becomes a candidate primary embedding again, and S0.4's per-OS binary distribution becomes the fallback. S1.5's client is async behind an executor seam. S2.1's engine keeps its threads behind the `background` capability, so passing this gate costs that driver and a serve half for the target, not a redesign of the kernel (ADR 0062) |
| **F: plan fragments** (ADR 0022) | A second content component needs a fragment, or finding 21 (a fragment compiled without the variant, which widened a pinned variant) bites a real user | Adopt operator-level substitution: the engine compiles the slot, and a component says only what one value operator means. Fired 2026-11-19 on finding 21: S5.4, ADR 0100 | S5.4, stage 5's component interface |
| **E: frame encoding** (ADR 0006) | S0.3's trend shows base64 or frame size on a hot path | Negotiate CBOR, which the protocol already allows for | The protocol's second encoding |
| **C: contract packaging** (ADR 0011) | A realistic contract passes 5 MB, or base64 bodies pass 25% of its bytes | The exploded projection, or a container form | The contract file |
| **D: DSL defaults** (findings 2, 35) | S3.1 | Decide the empty-array default and exclusions before the DSL freezes | Stage 3 |
| **P: the subsumption policy** (ADR 0016) | Pilot teams routinely set `block`, or exemptions without an expiry dominate real policies | Revisit the defaults on that evidence | S4.4 |
| **B: the broker's default specification value** (ADR 0011 decision 6) | The broker PR series lands and deployed brokers catch up | Stop publishing Janus contracts as `specification: "pact"` | S2.7, S4.3 |

## 5. Known debt, by stage

Everything the prototype left open, assigned to the item that needs it. The detail is in the
[findings](prototype/phase-9-findings.md) and the [kernel-boundary review](prototype/kernel-boundary-review.md).

| Item | Debt | Source |
|---|---|---|
| S0.1 | Plan grammar v1: every action namespaced, the core families reserved (`flow`, `value`, `expect`, `check`, `match`, `legacy`), v0 fragments read by the one-to-one mapping. A rename across the interpreter, both compilers and every corpus snapshot, with no verdict changing. It must land before `explain` output reaches users | ADR 0026 |
| S0.2 | Windows and macOS CI for the subprocess, and for the whole workspace | spike 1.3's open risk; ADR 0023 |
| S0.3 | The benchmark harness as a CI trend, which plan §14 promised and 9.1 found had never run; gates E and C depend on it | performance report §6 |
| S0.4 | Per-OS distribution of `janus-engine`; `engine-wasm/` graduating into `engine/` | ADR 0023 decisions 2, 4 |
| S0.5 | The codename reaches every surface, with no inventory and no rehearsal of the rename; the persisted identifiers (`janus-contract/1`, `janus-provider-shape/1`, the OCI media types, the broker `specification` value) need a dual-spelling rule | ADR 0011, ADR 0021 |
| S0.13 | A shape operator spelled in a reserved namespace compiles to that core action; the interpreter indexes an action's children without checking there are enough, and fragment validation checks names only | found landing S0.1; plan grammar §4.5, §5.3; the errors-are-values rule |
| S1.3 | Per-pair verification counts in the run summary (`pairs`, option A); a publish verb; compression on the publish path | finding 10; broker notes §11 |
| S1.4 | v3/v4 generators are dropped by `upgrade` and never applied in verification | new in this revision; `engine/kernel/src/legacy/upgrade.rs` |
| S1.5 | No TLS, proxy or timeout options in the CLI or the HTTP component | new in this revision |
| S1.6 | Plain-text and binary bodies; split from the rest of the body kinds on 2026-10-21 | task 3.5; S1.1's first run |
| S1.7 | The `request`/`response` part names and the HTTP 500 mismatch reply in the kernel; the `produce-message`/`consume-message` hooks designed and not built | kernel-boundary review 8, 9; spike 1.5; design 2.7 |
| S1.8 | Plugin-bearing v4 interactions have no path until S5.2 | new in this revision |
| S1.10 | `match:content-type` runs with no detector in live exchanges and verification | third-party component report §4 |
| S1.11 | Nothing in the module tree marks the legacy compiler as the permanent HTTP-shaped exception | kernel-boundary review 3, 6 |
| S1.12 | Matching captured values as a protocol operation; `explain` loading components | findings 31, 23 |
| S1.14 | The SDK specification and conformance suite have no provider side | new in this revision |
| S1.17 | A filtered run that verified what it replayed — or replayed nothing, because no recorded variant has the id it named — has status `verified` and exits 0 | found rebuilding the CLI; variant-semantics spec §5.1 |
| S1.18 | A regex matches anywhere in a value under Janus and the whole value under today's verifiers, so an unanchored pattern in a v1–v4 pact accepts more than it does today | S1.1's first run; shape-language spec §4.2 |
| S1.19 | `upgrade` drops v1–v4 generators, so a contract replays a recorded value where its pact generated one; a shape's `generator` member is parsed and never applied | S1.4; ADR 0034 decision 6 |
| S1.20 | **Member order in the document model** (moved from stage 5); the legacy body compiler typed to `serde_json::Value` | split from S1.6; finding 11; kernel-boundary review 5 |
| S1.21 | Form-urlencoded bodies | split from S1.6 |
| S1.22 | XML bodies, and the 156 pact-specification cases skipped for them | split from S1.6; task 3.5 |
| S1.23 | Multipart bodies | split from S1.6 |
| S1.24 | `Values`, `EachKey`, `EachValue` and `ArrayContains` compile to an error node | split from S1.6; task 3.5 |
| S1.25 | `upgrade` carries a body that is not JSON across with nothing asserted about it | split from S1.6; ADR 0036 |
| S1.26 | A rule on the pact's `Content-Type` header passes a reply that today's body check fails, when its regex expects a space before a parameter | found landing S1.23; ADR 0036 decision 4 |
| S1.29 | The CLI's output, grown an item at a time: errors that are wrong, duplicated or carry raw `details`, summaries, help text, and exit 1 for a broker run that never started | collected through S1.1–S1.28; ADR 0041 |
| S1.30 | Relative and missing mismatch paths; an absent value printed as `NULL`; unnamed members' labels; "a integer" | S1.22, S1.24, S1.25; ADR 0042 |
| S1.36 | Neither SDK is released, so a pilot builds one from source, and an installed one finds no engine | stage 1b's exit; ADR 0028's tripwire |
| S1.37 | The engine's logs reach no JVM logging framework, and the pact-js facade's `logLevel` does nothing | found verifying `example-provider-springboot` |
| S2.1 | The kernel starts threads itself, and the mock's server is `tiny_http`; the engine writes contract bytes | ADR 0062; gate W; finding 6 |
| S2.2 | The consumer's test verdict and per-interaction results reaching the engine | findings 4, 5 |
| S2.3 | Arming a variant recompiles its plan: cache per (handle, variant) | finding 28 |
| S2.5 | The compatibility facade is an unbudgeted hand-written layer | thinness audit |
| S1.38 | A v1–v4 `decimal` or `integer` rule decides by a number's value, not by how it is written | found by S2.5b |
| S1.39 | `upgrade` converts one of a map's `eachKey` and `eachValue` rules and drops the other (done) | found by S6.1a6a |
| S1.40 | `upgrade` drops the rules beside a list's `eachValue`, a size bound with no finding (done) | found by S1.39 |
| S1.41 | A v1–v4 list with a rule is compared with the pact's first element, not index by index, and an empty one is held to its size, so `janus verify` fails replies today's verifier passes (done) | found by S1.40 |
| S1.42 | An unlabelled reply today's verifier detects as another type, and an empty body under a `type` rule, pass `janus verify` (done) | found by S6.13 |
| S1.43 | A v4 message produced with no type passes `janus verify` where today's verifier holds it to its contents' type as metadata (done) | found by S1.42 |
| S1.44 | An upgrade finding's `target` is an index in the pact's order, and the contract's interactions are in identity order (done) | found by S1.43 |
| S1.45 | A frame the engine cannot read is answered with no id, and an SDK waits for ever (done) | found by S6.1b2 |
| S1.46 | `janus upgrade` refuses a pact that has an interaction with an empty description (done) | found by S6.1b6c |
| S1.47 | A v1–v4 rule about text fails a `null`, a list or a number today's verifier passes (done) | found by S6.1b6d |
| S1.48 | An SDK's verification failure, and a teardown hook's, may give no reason (done) | found by S6.1b6d |
| S1.49 | A v1–v4 `contentType` or `boolean` rule on a JSON value is not applied as today's verifier applies it (done) | found by S1.47 |
| S1.50 | A contract's `content-type` shape detects only JSON, so an upgraded `contentType` rule can fail the pact's own example (done) | found by S1.49 |
| S2.16 | A `Content-Type` is compared as written, not as a media type | S3.3 and S3.4, brought forward by S2.5b |
| S2.5d | pact-jvm's Groovy, Spock and Kotlin DSLs have no facade, nor does its V4 `PactBuilder` but for its plugin calls (S5.2f4) | split from S2.5b |
| S2.17 | A v1–v4 rule read as a plugin's, such as `ignore-order`, upgrades on an array to an `each-like` with no finding | found by S2.5b |
| S2.18 | A failed alternative of an `OR` that passed is counted as a mismatch, so `janus verify` fails what today passes | found by S2.17 |
| S2.6 | The conformance suite does not cover test-framework integrations, the facade or per-language refusals | conformance report §7.2 |
| S2.19 | The conformance suite does not cover the Janus DSL's test-framework integrations | deferred by S2.6; ADR 0076 decision 6 |
| S2.20 | A multipart body `pact_ffi` builds names its boundary only on the header, so its parts convert with nothing asserted | found by S2.6 |
| S2.7 | The rename itself, whenever §7.1 answers; contracts and components already published under the codename must stay readable | ADR 0011; §7.1 |
| S2.10 | A Janus contract's XML text is trimmed as today's verifier trims a pact's, CDATA sections included | found in review of S1.22; ADR 0039 decision 2 |
| S2.11 | A Janus SDK overwrites the contract, so of several test files recording one pair, the last wins | ADR 0063 decision 7 |
| S2.12 | A contract has no message form: `upgrade` drops messages, and a consumer session cannot hand one to a test | ADR 0046; moved from S6.2 by S2.5a |
| S2.13 | A transport holds one armed interaction, and its first request ends the arming | found building S2.5a; ADR 0066 |
| S2.14 | Neither SDK can build a message interaction, or hand its test the message the engine answers | ADR 0067 decision 6 |
| S2.15 | A served example that is octets reaches the test as its base64 text | found building S2.5c |
| S3.3 | `http:media-type`, and list-valued headers | finding 1 |
| S3.1 | The empty-array default; exclusions in the DSL; correlated fields | findings 2, 35 |
| S3.5 | The exchange loop's match decision is a log line, not an event | variant ergonomics report, recommendation 3 |
| S4.4 | A `provenance` selector on exemptions | finding 9B |
| S4.1, S4.2 | Provider-shape recording in provider test frameworks; importers that emit selectors | tasks 7.2, 7.3; ADR 0025 |
| S4.1 | Recording names an interaction by the consumer's words and takes decoded values, so no provider's own suite can use it | spike 7.3 §2; found reviewing stage 4 |
| S4.5, S4.6 | Whether N×M recomputation scales (measured: ADR 0095, on read and per pair); message-only providers in the broker view (`check` on a message contract is built, ADR 0090) | broker notes §12 |
| S4.7 | Every component operator is opaque to the walk, built-in ones included; `matcher/compare` is specified and not built | component-interfaces spec §7.5; found reviewing stage 4 |
| S4.8 | No shape can be derived for a message producer, and nothing identifies a message's operation for a selector (both built: ADR 0090, ADR 0091) | ADR 0025's and ADR 0086's tripwires; asked 2026-11-13 |
| S4.10 | No provider-shape plugin for Drift; waits on Drift publishing its plugin interfaces and SDK | provider-shape plugin proposal; 2026-11-18 |
| S4.11 | A check tries every provider-shape entry for every interaction (done: ADR 0096) | ADR 0095; found measuring S4.5 |
| S5.3 | `encode` sees the shape; decode errors and degradations reach the user (done: ADR 0101) | findings 12–14 |
| S5.1 | Recording the components that took part (done: S5.1a, ADR 0097); registry credentials (done: S1.27, ADR 0052); `wkg` artifacts (done: S5.1b, ADR 0098); signing (done: S5.1c, ADR 0099); generally available, with a guide (done: S5.1d, ADR 0104) | findings 15–17 |
| S5.2 | Interactions that need a pact plugin are refused (ADR 0045); split into S5.2a–h by ADR 0106 (the subprocess loader done: S5.2b, ADR 0108; the bridge and its handshake done: S5.2c, ADR 0109; a v1–v4 pact's plugin content verified: S5.2d, ADR 0110; plugin transports verified: S5.2e, ADR 0111, and their request filters and output: S5.2i, ADR 0114; the bridge released with the engine and declared by both SDKs' verifiers: S5.2h, ADR 0112; field-level rules and generators: S5.2g, ADR 0113; the consumer side, with a contract form, both facades and a plugin's own mock: S5.2f, ADR 0115 to ADR 0118, so all of S5.2 is done) | S1.8 |
| S5.5 | Out-of-process containment and command form (moved to S5.2b by ADR 0106; done: ADR 0108); the subprocess binding has no author guide and is not generally available | findings 18, 20 |
| S5.6 | A multipart part's body reaches only the built-in content components (done: ADR 0103) | ADR 0040 decision 3 |
| S5.8 | A component's substitutions do not reach content embedded in a slot | ADR 0103 |
| S5.9 | A declared component's generators and variant dimensions are refused at load: nothing calls them (built: ADR 0119; its exit waits on a component from outside the core team) | ADR 0104 |
| S5.10 | No component conformance corpus exists, though spec §9.4 specifies one (done: ADR 0105) | ADR 0104 |
| S5.11 | An in-tree component has no `component/hello` document, so nothing indexes a built-in as spec §9.1 says (done: ADR 0122) | ADR 0105 |
| S5.12 | No protobuf body has a document, so a Janus contract cannot shape one and `janus derive` reads no `.proto` (done: ADR 0123) | ADR 0106; ADR 0088 decision 8 |
| S5.13 | A declared component's hooks are refused at load, and the changes a hook component's handshake declares are not read (done: ADR 0121) | ADR 0104; ADR 0108 decision 7 |
| S5.14 | A pact plugin's generators, field-level or whole-body, have no contract form: `janus upgrade` drops them, and a mock cannot fill a field-level one (done: ADR 0120) | ADR 0115 decision 6; ADR 0116 decision 5 |
| S5.15 | A transport over the WASM binding is specified and refused at load | ADR 0104 |
| S5.16 | The protobuf component is a release file, not an OCI artifact a project can declare signed | ADR 0123 decision 1 |
| S5.4 | Fragments: the variant, decoding in the plan, action configuration (done: ADR 0100) | findings 21, 22, 24; gate F |
| S5.7 | A declared component's operators are opaque to `janus check`, which loads none (done: ADR 0102) | ADR 0087 |
| S6.6 | A provider test under Vitest, Jest or Spock is one test for the whole run, where JUnit 5 has one per interaction | asked by a community member, 2026-11-12; moved from S3.7 |
| S6.7 | A recorder reads no framework's own test response, and the test writes its operation's template by hand | ADR 0086 decision 8 |
| S6.8 | No shape is recorded from verification traffic (`observed`) | ADR 0086 decision 9 |
| S6.9 | No content component reads Avro, so an AsyncAPI payload in Avro derives no shape | split from S4.8 |
| S6.10 | A Janus contract's broker page is raw JSON under a "could not be rendered as a pact" note | broker notes §7.3, §10 row 10; found by S4.3a |
| SA.3 | The security review an agent with provider access needs | AI-layer notes §4 |

## 6. Risks

| Risk | Where it bites | Mitigation |
|---|---|---|
| **One pipeline carries everything** until S2.9: Rust, Node, the JDK, WASM, a registry and the demo, under one tag namespace | Stages 0–2 | ADR 0027: the SDKs leave at stage 2's exit, and S0.10–S0.11 build the pieces that move needs before it is urgent |
| **Volunteer capacity.** This is a multi-year build for a volunteer-driven project | Every stage | Providers-first ordering puts value in users' hands at stage 1a and stops depending on later stages. The specifications and conformance suite let contributors work in parallel without drifting apart |
| **Stage 1 is the biggest stage**, not the L the first revision sized it. "Exactly as today" covers generators, TLS, XML and form bodies, message pacts, a broker client and in-test state handlers, none of which the prototype has | Stage 1 | Split into 1a, which ships a CLI verifier with value on its own, and 1b. S1.1's harness turns "exactly" into a number from the first week, so scope is discovered early rather than at the pilot |
| **The Osborne effect.** Announcing MkII stalls today's Pact before MkII is ready | Stages 1–3 | Stage 1 improves life for today's users with no migration at all. The compatibility facade keeps the consumer migration mechanical |
| **Native binaries.** Per-OS binaries were the pain of pact-ruby-standalone | Stages 0, 2 | The per-run, EOF-exit lifecycle (spike 1.3); distribution through each ecosystem's normal package channel; gate W as the way out |
| **Specification governance.** Specs nobody can change become a bottleneck, and specs anyone can change stop meaning anything | From stage 0 | The rule Janus followed: every change lands in the spec, the corpus or the conformance suite in the same change, and ADRs record the contested ones. Who approves them is a community question |
| **The name comes late.** Users will not weigh in until they can run their pipelines, so the codename reaches brokers and registries before the rename, and a rename then touches them | Stages 0–3 | S0.5 inventories every surface and rehearses the rename in CI; the persisted identifiers are read under both spellings for one major version, so nothing is republished |
| **Maintainer identity.** pact-jvm ceasing to be an independent implementation | Stage 2 | The JVM SDK is a real product with its own maintainers and idiomatic layer; the JVM report (task 6.3) shows what they would own |
| **Findings the prototype could not produce.** No real team used Janus, so several tripwires (variant budgets, exclusions, subsumption noise at scale) never had data to fire on | Stages 3–4 | Pilot teams at each stage exit, and the tripwires in §4 watched deliberately |

## 7. Questions for the community

The charter says these belong to the community, and this plan does not decide them. What it can do is
say why each one matters, what the prototype found that bears on it, and which items wait on it.

1. **Naming and versioning.** Janus writes its own contract format and does not claim to be "pact
   v5" (ADR 0011). Some of the options:
   - make that format the Pact specification's next version;
   - keep it a separately versioned format under the Pact name;
   - brand the whole redesign (the RFC's "MkII", "Pact 6").

   The format's identifier is written into every contract, so the first revision wanted this decided
   before stage 2 ships a major version. This revision expects it later: people will not have an
   opinion until they can run their pipelines on the real thing (§3). So stage 2 may ship under the
   codename, and S0.5 makes the rename, whenever it comes, mechanical and backward-readable. Waits on
   it: S0.9, S2.7.
2. **Where it lives, and who owns what.** The engine, the specifications, and conformance sign-off each
   need an owner. The prototype suggests sign-off can be mechanical (a build passes the suite, ADR 0017),
   which leaves people deciding what goes into the specification rather than whether an SDK complies.
   The engine could live beside `pact_matching` in pact-reference, which it forked, or in a repository
   of its own. Waits on it: S0.7, S0.8, and the same timing applies: the work happens here (S0.6) until
   there is something to move.
3. **Funding.** Stages 1 and 2 are large, and providers-first means stage 1a pays back before stage 2
   finishes. Whether that is foundation sponsorship, vendor contribution or grants is not this plan's to
   say.
4. **When today's implementations go into maintenance mode.** The RFC ties it to each SDK passing
   conformance on the new engine. This plan's stage exits make that measurable per language, on both
   sides. The timeline around them is the community's. Waits on it: S6.4.
5. **How the broker's API evolves.** The broker notes (task 7.5) set out a PR series for provider shapes
   and decisions. How far the open-source broker and PactFlow each go is theirs to decide. S4.3 makes
   each row in the Ruby broker and in its Rust port, behind a `janus` feature that is off unless a
   deployment sets it, so a row can merge before the community has decided the whole. Waits on it:
   S4.3, gate B.

## 8. Closing the prototype

The charter defines "prototype complete" as follows. Each condition is now met.

| Condition | State |
|---|---|
| Phases 0–9 done or explicitly descoped by ADR | Done: this task closes Phase 9 |
| Every success criterion has a demo or a written finding | All seven met ([RFC feedback](prototype/rfc-feedback.md) §6) |
| Every unresolved-questions row has an answer or an honest "still open" | Yes ([RFC feedback](prototype/rfc-feedback.md) §2; plan §13) |
| The report and the staged plan are published for community review | The [community report](prototype/prototype-report.md), this plan, and the revised RFC on [PR #146](https://github.com/pact-foundation/roadmap/pull/146) |

What happens to this repository was itself a question for the community. ADR 0027 answers it: the real
build proceeds here, hardening the prototype in place, with §2 as the inventory of what that means and
the SDKs graduating into their existing repositories at stage 2's exit. §7.2 can still move the
permanent part; the history comes along.

## Revision

**2026-10-11.** The first revision was a proposal; this one is the plan the repository works from. A
review against the Phase 9 findings, the kernel-boundary review, the RFC, the ADR backlog, the broker
notes and the code found three structural problems and a list of gaps, all folded in:

- **Every item has an id, a size and an exit** (principle 6), so progress can be recorded against it.
- **The repository layout is decided** (ADR 0027, same day): build here, the executable
  specification stays together, the SDKs are incubated and graduate into pact-js and pact-jvm at
  stage 2's exit (S2.9), and S0.10–S0.12 make the split cheap now.
- **Stage 0 is split** into what can start now (0a) and what waits on §7 (0b). Two decisions the first
  revision left to "either works" are now stated as assumptions: the build happens here (S0.6), and the
  codename stays, with the rename made mechanical and rehearsed rather than forbidden (S0.5). The
  community's answers are not expected until people can run their pipelines on the real thing, so
  nothing before stage 2 blocks on them and stage 2 may ship under the codename (S2.7). The
  plan-grammar v1 rename moved
  from stage 1 to the first item of stage 0a, since the first revision said both that stage 0 publishes
  the grammar as v1 and that stage 1 renames it.
- **Stage 1 is split and resized** from L to XL, as 1a (the CLI verifier) and 1b (provider-side
  integrations). Items that a drop-in verifier needs and the first revision lacked: a differential
  harness and fixture corpus (S1.1), the broker client's home (S1.2), v3/v4 generators (S1.4), TLS,
  proxies and timeouts (S1.5), multipart and binary bodies (S1.6), flag parity (S1.13), the provider
  side of the SDK specification and the JVM and JS provider integrations (S1.14, S1.15). Items moved
  into stage 1 from later stages because stage 1 depends on them: member order (finding 11, from
  stage 5) and the legacy body compiler's retyping (kernel-boundary review 5) for XML bodies; the
  message hooks (from stage 6) for message pact verification; the HTTP component's client half (from
  stage 2). Items that stage 1 cannot do and now says so: plugin-backed v4 interactions (S1.8, closed
  by S5.2). Two gaps in neither the findings list nor the first revision: `match:content-type` runs
  with no detector in live runs (S1.10), and the legacy compiler's boundary (S1.11).
- **Added:** the benchmark trend as an item (S0.3; gates E and C could never fire without it); the
  conformance suite's own gaps and the facade's thinness budget (S2.5, S2.6); `upgrade` output as
  the rename as a non-blocking item (S2.7); secrets in recorded contracts (S2.8); the exchange
  loop's match decision as an event (S3.5); the broker's offline-WASM host and the message-only
  provider view (S4.5, S4.6); component signing (S5.1); the protocol-level test client in §2; the
  AI-assisted layer as an optional stage; a cross-cutting security table; documentation per stage exit;
  and a "not staged" list for the RFC's future possibilities.
