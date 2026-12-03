# 0121 — A declared component runs hooks at the points its handshake declares, changing only what both declarations allow

- **Status**: accepted; decision 3 is amended by [ADR 0122](0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md),
  which registers `oauth2` by its handshake
- **Date**: 2026-12-03
- **Plan tasks**: S5.13 (hooks from a declared component)
- **Amends**: [ADR 0104](0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md)
  decisions 1 and 3, which now cover `hook/invoke` over WASM, and
  [ADR 0108](0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md)
  decision 7, which bound every interface but `hook`, and decision 5, whose deadline a hook call does not take
- **Evidence**: component-interfaces spec §3.3 (`contributes.hook-points`), §8 and §9; lifecycle-hooks
  spec §4.3, §5.4, §8.1, §8.5 and §11; `engine/kernel/src/hooks/runner.rs` (`HookRunner::new`,
  `invoke_component`) and `hooks/invoke.rs` (`apply_changes`); `component/loader.rs`'s `check_handshake`,
  which refuses `hook`; `component/wire.rs`, which has no `hook/invoke`; `engine/component-oauth2`, the one
  hook component, registered by name with `register_hook_component`

## Context

A hook configuration may run a component: `run: { kind: component, component: <name> }`. The engine finds
that component only among those the embedding registers with `register_hook_component`, and the CLI and
`janus-engine` register one, the built-in `oauth2`. A component a project declares cannot be a hook. The
loader refuses any handshake that implements `hook` as `component-invalid` (ADR 0104 decision 3), because
neither out-of-process binding forwards `hook/invoke` (ADR 0108 decision 7).

The specifications already describe the rest. A handshake's `contributes.hook-points` lists, per point,
the context members the component may change (component-interfaces spec §8.2). An entry's `changes` may
narrow that list but never widen it: the engine takes the intersection (lifecycle-hooks spec §4.3). The
engine reads only the entry's `changes`. A registered component has no handshake to read, so it can change
whatever its entry lists.

The two specifications also disagree on the error for an undeclared change. Component-interfaces §8.2
says `component-failed`, naming the member. Lifecycle-hooks §4.3 says `hook-change-refused`, and the
runner uses that for every implementation.

A hook's deadline is its entry's `timeout-ms`, with a default for each point (lifecycle-hooks spec §5.4).
A component's calls are bounded by its declaration's `limits.deadline-ms`, or by the binding's default.
For a component hook, the spec says the binding enforces the deadline, but no code passes the hook's
deadline to the binding.

## Decision

1. **Both out-of-process bindings forward `hook/invoke`, through one client in `component::wire`.**
   - The client implements `HookComponent` over any `Pipe`, as `PipeClient` implements content and
     matcher. The WASM and subprocess loaders bind it when a handshake implements `hook`.
   - `wire::serve` answers `hook/invoke` for a native component, so the serialising binding and the
     conformance runner reach a hook as they reach the rest.
   - The body is the schema's `{ point, context, config? }`. The context carries `deadline-ms`, as it
     does for every implementation.
2. **A run's hooks find a declared component by its name.**
   - A `component` hook names a component the run's `components` declare, or one the embedding
     registers.
   - A component the embedding registers is in-tree, so a declared component with the same name is
     `component-conflict` (spec §2.4), and `engine/hello` lists it.
   - Hooks run only in a verification (lifecycle-hooks spec §2.4), so only `verification/verify`'s scope
     is searched.
   - A broker's pacts bring only plugin bridges with them, and a bridge is not a hook. So the runner is
     built once, from the scope as it stands before the first exchange.
3. **What a hook component may do is read from its handshake's `hook-points`.**
   - A handshake that implements `hook` and declares no hook points, or declares hook points without
     implementing `hook`, is `component-invalid` at load. This is the same rule as a transport with no
     kinds.
   - A point the engine does not know is ignored, because the vocabulary is open (lifecycle-hooks spec
     §12.2).
   - The embedding registers a native hook component with the hook points its handshake would declare,
     and the engine reads them in the same way. `oauth2` declares `before-verification` with no changes,
     and `before-request` with `parts.request.headers`. There is no privileged path (spec §9.1), even
     before S5.11 gives in-tree components their handshakes.
4. **An entry at a point its component does not declare is refused before the first exchange, as
   `hook-unavailable`.**
   - Like an implementation kind the embedding cannot run, it is a hook that would never do what its
     configuration says.
   - `details` names the `component` and the `points` it declares, beside today's `kind`, `hook` and
     `implementations`.
   - A configuration naming a component that does not implement `hook`, or one that is neither declared
     nor registered, is refused the same way.
5. **A change is applied only if the point permits it, the entry lists it and the handshake declares it
   at that point.**
   - This is lifecycle-hooks spec §4.3's intersection. An entry that lists more than its component
     declares is not refused when the run starts. The extra changes are refused when the hook makes them.
   - The refusal is `hook-change-refused` for every implementation, and its message says which
     declaration left the change out. Component-interfaces §8.2 changes from `component-failed` to
     match. The component did not fail: the engine refused what it asked for, and that refusal belongs to
     the hook system.
   - As today, nothing is partially applied, and the point's `on-failure` policy applies.
6. **A `hook/invoke` call's deadline is the hook's own**, its entry's `timeout-ms` or the point's default.
   The declaration's `limits.deadline-ms` does not apply to it.
   - `Pipe` gains a call with an explicit deadline. The WASM binding sets the epoch deadline for that
     call, and the subprocess binding waits that long before it kills the process (ADR 0108 decision 3).
   - An expired deadline is the `timed-out` outcome (lifecycle-hooks spec §5.1), not `errored`. The
     binding's `component-timeout` error is kept as the invocation's `error`.
   - A process that was killed is started again for the next call, so a hook's state across calls is
     the component's to rebuild, as a subprocess transport's is.
7. **`hook/invoke` over WASM joins what ADR 0104 calls generally available**, with the handshake's
   `hook-points` and the hook schema's `Invoke` and `InvokeResult`. Over the subprocess binding, it is
   generally available when that binding is (S5.5). `Documentation/component-author-guide.md` gains a
   section on writing, testing and declaring a hook.

## Alternatives considered

- **Take the entry's `changes` alone, as now.** Then a hook component's declaration would mean nothing,
  and the person reviewing a configuration could not tell what a third party's hook may touch without
  reading its source. That reviewability is the reason hooks declare their changes (lifecycle-hooks spec
  §4.3).
- **Refuse an entry that lists more than its component declares, before the first exchange.** This fails
  early. But an entry is often written once for a group of hooks, and the specification already defines
  the intersection. A refusal at the first change names the hook, the path and the declaration, which is
  as useful as an early refusal and does not stop a run whose hook never makes the extra change.
- **Call a component at a point its handshake does not list, and let it answer `skipped`.** `oauth2` does
  this for points it does not know. But a configuration that puts a signing hook at `state-setup` would
  then run green while signing nothing. Lifecycle-hooks spec §8.5 refuses that kind of silent degradation
  for an implementation kind, and the same reasoning applies to a point.
- **Keep the component's `limits.deadline-ms` for hook calls.** Then a hook would have two deadlines, and
  the context's `deadline-ms` would tell the hook the wrong one.
- **Search the consumer session's scope too.** The consumer side has no point a component hook serves
  today (lifecycle-hooks spec §2.4). `produce-message` and `consume-message` reach it when a consumer
  session runs hooks, which no item builds yet.

## Consequences

- **Exit:** one signing hook, written as a WASM component and again as a subprocess one, signs a request
  that a provider refuses unsigned, and `janus verify --config` passes with either.
  - The WASM hook is `third-party/janus-sign`, a workspace of its own like `janus-csv`.
  - The subprocess hook is `third-party/janus-sign-js`, in JavaScript with no dependencies, like
    `janus-csv-js`.
  - The provider is `tools/test-servers`' `SigningProvider`, which computes the signature itself.
  - The same `janus verify` run, with an entry that lists a change the handshake leaves out, fails the
    exchange with `hook-change-refused`.
  - The hook's conformance cases are in `third-party/janus-sign/conformance/`. They run through the WASM
    binding with `janus component check`, and through the subprocess binding with `--config`.
  - These are `cli/tests/cli.rs`'s tests. `engine/kernel/tests/hooks.rs` holds a declared component to
    decisions 2 to 6, and `engine/component-host/tests/subprocess.rs` holds the subprocess binding to
    decision 6, against its misbehaving fixture, which now has a slow hook.
- `register_hook_component` takes the component's version and hook points. `oauth2`'s registration and
  the kernel's hook tests change to match. `engine/hello` lists `oauth2` among its in-tree components,
  as a `hook`; nothing pinned that list.
- `check_handshake` stops refusing `hook` when the loader bound it. `Resolved` gains the hook client and
  its hook points, and the conformance runner's `Binding` and `wire::serve` take a hook.
- A configuration that ran `oauth2` at a point other than its two now fails before the run, where before
  every exchange skipped it.
- Specification changes:
  - component-interfaces spec §1 adds hook components to what is generally available, §3.2 refuses a
    hook handshake that declares no point, §8 drops its "not built yet" note, and §8.2 names the points,
    `hook-change-refused` and the deadline;
  - §9.2 and §9.3 give a `hook/invoke` the hook's deadline;
  - lifecycle-hooks spec §8.1 drops its "not built yet" note and says how a component hook is found, and
    §11 extends `hook-unavailable`'s `details`;
  - the component author guide gains §11, a hook component.
- `janus verify` accepts a configuration it used to refuse, and `engine/hello` changes. Both are changes
  to what a release ships, and need an `engine` change file.
- **Tripwire:** a hook that has to observe a point with no context member it could change, such as a
  hook that only times the run. It declares the point with no changes, and this design serves it. If an
  author finds it wants a wildcard point instead, the vocabulary's openness means a list of points it
  knows can never be complete, and the handshake form should be reconsidered.
