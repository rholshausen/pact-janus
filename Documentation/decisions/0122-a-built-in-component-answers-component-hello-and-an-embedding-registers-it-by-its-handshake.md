# 0122 — A built-in component answers `component/hello`, and an embedding registers it by its handshake

- **Status**: accepted
- **Date**: 2026-12-03
- **Plan tasks**: S5.11 (in-tree components answer `component/hello`)
- **Amends**: [ADR 0057](0057-the-http-component-runs-http-status-class-as-an-in-tree-matcher.md)
  decision 2, whose `register_matcher` names a matcher and its actions in code;
  [ADR 0087](0087-compare-the-built-in-components-operators-by-their-own-matchers-and-a-compare-each-declares.md)
  decision 1, which has the native binding answer `comparability`;
  [ADR 0119](0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md)
  decision 1, which refuses a component named `pact` only when it contributes generators; and
  [ADR 0121](0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md)
  decision 3, whose `register_hook_component` takes a hook's points in code
- **Evidence**: component-interfaces spec §3.2, §3.3, §9.1 and §9.4; engine-protocol spec §5.3
  (`components`); `engine/kernel/src/protocol/engine.rs` (`with_components`, `declare_in_tree`,
  `register_content`, `register_matcher`, `register_hook_component`, `IN_TREE_VERSION`);
  `component/loader.rs`'s `check_handshake`; `component/conformance.rs`'s `Binding.hello`, which a built-in
  leaves `None`; `protocol/contributions.rs`, which asks an in-tree matcher's trait for comparability
  and answers `pact:` generators itself; `cli/src/register.rs` and `engine/wasm/src/lib.rs`

## Context

Spec §9.1 says a built-in's handshake happens too. A built-in declares its contributions as a declared
component does, is indexed the same way and passes the same namespace check, and the engine has no
privileged path to what it can do. None of that is built. A native embedding registers a built-in with a
call per interface, and what the built-in contributes is that call's arguments:

- `with_components` takes transports keyed by kind, and asks each one's trait what the kind declares.
- `register_content` puts a content component in the registry, which asks its `handles` what types it
  reads. A separate `declare_in_tree("content", "json", "1.0.0")` names it.
- `register_matcher` takes the action list, and the walk asks the matcher's trait for each operator's
  comparability.
- `register_hook_component` takes the hook points.

Every built-in claims the version 1.0.0, from one constant. Nothing checks a built-in's names against
its namespace, or a substitution against its actions. `component/hello` through the native binding is
`operation-unsupported`, so no conformance case can assert a built-in's handshake (ADR 0105).

The HTTP component is two in-tree entries, a transport and a matcher, each named `http`. The `pact`
generator component, which spec §7.3 says every engine has, is not an in-tree entry at all. The scope
answers its generators by their namespace, and the loader refuses a declared `pact` only when it
contributes generators.

S5.11's exit says `engine/hello`'s in-tree list is read from the handshakes. There is no such list:
`components` names only the loaders. ADR 0121's consequence, that `engine/hello` lists `oauth2`, was wrong
when it was written.

## Decision

1. **Each built-in answers `component/hello` through the native binding.**
   - Its crate gives its handshake result as a document, the one a WASM component would answer.
     `wire::serve` answers `component/hello` from it, picking the protocol version from the request as a
     component does: one it does not speak is `protocol-version-unsupported`.
   - So the serialising binding and the conformance runner reach a built-in's handshake as they reach
     its other operations, and `Binding.hello` goes.
   - The built-ins are:
     - `json`, `xml`, `text`, `form` and `multipart`, which are content;
     - `http`, which is transport and matcher, or matcher alone where it is built without its
       transport, as `janus-engine.wasm` builds it;
     - `oauth2`, which is a hook;
     - `pact`, which is a matcher contributing generators and no action. Every engine has it, so the
       kernel registers it itself.
   - Each answers its own version, 1.0.0 for every one today. A built-in's version moves with its
     document (spec §12.1), not with the engine's, and `IN_TREE_VERSION` goes.
2. **An embedding registers a built-in by its handshake, through the loader's own checks.**
   - `Engine::register_component` takes the built-in's bound interfaces and its handshake document. It
     replaces `declare_in_tree`, `register_content`, `register_matcher`, `register_hook_component` and
     the transports `with_components` takes.
   - The engine sends the built-in the `component/hello` a loader sends, granting nothing, through the
     native binding. The answer goes to the `check_handshake` a declared component passes: the name, the
     reserved namespaces, every contributed name in the component's own namespace, an interface for each
     one declared, a transport's kinds, substitutions, comparabilities, generators, facets and hook
     points. What comes back is a `Resolved` whose source is `in-tree`.
   - A refusal is a value. An embedding treats it as a defect in what it was built with: the native
     embeddings and `janus-engine.wasm` each build their engine in a test, so a built-in the engine
     refuses fails CI and never reaches a release.
   - Two built-ins with one name are `component-conflict`, as two declared components are.
   - Content precedence is still registration order: XML before text.
   - `register_kind` stays (ADR 0094). It holds a kind's declarations for an embedding with no
     transport, and registers no component.
3. **What the engine knows about a built-in is read from that handshake, as for a declared component.**
   - A content component is asked about the types its `content-types` declare, not about the types its
     `handles` accepts. The registry routes a built-in as it routes a declared component.
   - A transport is started for the kinds `contributes.transports` names. What each kind declares
     (`exchange-parts`, `content-slots`, `outcome-slots`, `credential-members`, `prepares`, `hosts`) is
     read by the code that reads a subprocess transport's, moved out of `TransportClient` so both use
     it. The HTTP component's `kind.rs` builds both its handshake entry and `register_kind`'s
     declarations, so the two cannot drift.
   - A matcher runs the actions its handshake contributes. The walk reads each operator's comparability
     from its `operators` entry. `MatcherComponent::comparability` goes, and so does the path that asks
     an in-tree matcher's trait.
   - `pact`'s generators are found by their names, as a declared component's are, and the scope's
     `pact:` shortcut goes. `pact` is an in-tree name, so any declared `pact` is `component-conflict`.
     The legacy layer still calls it directly for a v1–v4 pact's generators (ADR 0034), as it reads a pact
     in its own terms.
   - A hook component's points are its `hook-points`.
   - The engine asks a built-in none of these questions in code, so each fact has one source: its
     document. A built-in's content and transport are reached through wrappers that answer `handles` and
     a kind's declarations from its handshake, as a loaded component's clients do. The traits keep those
     methods, since they are how the engine asks any content component or transport, and
     `MatcherComponent::comparability` goes.
4. **A `content-types` pattern may name a structured syntax suffix.**
   - Beside a media type and `type/*`, an entry may be `type/*+suffix` (RFC 6839), which matches any
     subtype of `type` ending in `+suffix`. This is how today's built-ins read XML and JSON, and how a
     third party's would.
   - The built-ins declare:
     - XML: `application/xml`, `text/xml`, `application/*+xml` and `text/*+xml`;
     - JSON: `application/json`, `application/*+json` and `application/graphql`;
     - text: `text/*`;
     - form: `application/x-www-form-urlencoded`;
     - multipart: `multipart/*`.
   - JSON's declaration is narrower than its `handles` today, which takes `pact_models`' reading: any
     `application` subtype that begins with `json`. A type such as `application/json-seq` is not JSON's
     any more. It is a sequence of JSON texts that no JSON parser reads whole, so the narrowing is a fix
     for a Janus contract.
5. **`engine/hello` lists the in-tree components.**
   - `components` gains `in-tree`, each entry `{ name, version, interfaces }` read from a built-in's
     handshake, in name order, beside `loaders`.
   - A host learns from the handshake which built-ins answer a requirement, and at which version. Until
     now it learned that from a `component-unavailable`.
   - This makes ADR 0121's consequence true. Contributions are not listed: a host needs to know who
     answers, not what they contribute.
6. **Each built-in's handshake is a conformance case.**
   - `corpora/components/<name>/hello.json` asserts the whole document through the native and
     serialising bindings, for all eight built-ins.
   - `oauth2` and `pact` get directories of their own. `pact` gets a `generator/generate` case and an
     `unknown-generator` one, and `oauth2` a hook call at a point it skips.
   - `tools/corpus` builds each built-in from the same registration the embeddings use, so the corpus
     checks what ships.

## Alternatives considered

- **Keep routing a built-in by `handles`, and declare `content-types` beside it as a description.** Then
  there are two sources that can disagree, and the one a reviewer reads is the one the engine ignores.
  Spec §3.2 calls the handshake the only source of truth so that this cannot happen.
- **Read a built-in's identity from its handshake, and keep the per-interface registrations for what it
  contributes.** The exit would be met. But the privileged path spec §9.1 forbids would stay, and a
  built-in's actions and comparabilities would still bypass the checks every third party's pass.
- **Build each built-in's document from its Rust trait methods.** A case asserting the document would
  then assert the code, and the trait would stay the source of truth. Writing the document and reading
  it everywhere is what makes a built-in conform rather than merely agree.
- **Make the built-ins declarable, through an `in-tree` source kind.** A project could then leave one
  out. That is a different question, whether a run's built-ins are chosen at all, and nothing asks it.
- **Keep JSON's whole `json*` prefix with a pattern form of its own.** No type outside v1–v4's reading
  needs a prefix pattern, and no fixture in `corpora/` has such a type. A pattern that exists for one
  quirk would be a vocabulary third parties have to read for nothing.

## Consequences

- **Exit:**
  - Each built-in's `component/hello` is a case under `corpora/components/`, run by `tools/corpus`
    through both bindings.
  - `engine/hello`'s `components.in-tree` is read from those handshakes. `cli/tests/janus_engine.rs`
    pins `janus-engine`'s list, and `engine/component-host/tests/engine_wasm.rs` pins
    `janus-engine.wasm`'s, whose `http` is a matcher alone.
- The registration API changes for every embedding: `cli/src/register.rs`, `engine/wasm`,
  `benchmarks/janus`, and the kernel and component-host tests that build an engine with
  `with_components`. A test stub registers with a handshake, as a third party would.
- A requirement for `transport/http` or `matcher/http` is answered by one component, `http`, implementing
  both. `check_requirements` reads a built-in's interfaces from its `Resolved`.
- A declared component named `pact` is refused as `component-conflict`, where one contributing no
  generators used to load.
- A body whose type only begins with `json` is no longer decoded by JSON. In a Janus contract it is
  undecoded octets. A v1–v4 pact with one is compiled as JSON by the legacy layer, which reads
  `pact_models`, and its decode now fails where today's verifier parsed it. No fixture has one. If a
  pilot finds one, it is a disagreement for the ledger, closed by adding the type to JSON's declaration.
- Specification changes:
  - component-interfaces spec §3.3 adds the suffix pattern, as does `handshake.schema.json`'s
    `media-type` description;
  - §7.3 makes `pact` an in-tree name, §7.5 drops the native `comparability`, and §9.1 and §9.4 drop
    their "not built yet" notes;
  - engine-protocol spec §5.3's `components` row gains `in-tree`, and so does component-interfaces spec
    §10.1's example. The engine-protocol examples show older engines, and stay as they answered. The
    hello schema leaves a capability's value open, so the SDK bindings do not change.
- `engine/hello` changes, and so does which types JSON decodes. Both change what a release ships, and
  need an `engine` change file.
- **Tripwire:** a built-in that needs to declare something the handshake cannot say. Grow the vocabulary
  for every component, or narrow the built-in. Never give the built-in a declaration only the native
  binding can make: that is the privileged path this ADR removes.
