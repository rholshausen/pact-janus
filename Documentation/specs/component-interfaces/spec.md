# Component interfaces specification (v1, final)

Plan task: **2.6**. Status: **final**.

This document specifies the four interfaces the kernel loads behind it — **transport**, **content**,
**matcher** and **hook** — the pipe they speak, how a component declares what it contributes, how
built-in and third-party components are held to the same interface, and how an out-of-tree component is
named, distributed, sandboxed and resolved.

Its architecture is fixed by two decisions.
[ADR 0012](../../decisions/0012-one-interface-two-bindings.md) makes a component interface *the engine
protocol's frame shape turned around* — the engine calls, the component answers, with schema-governed
JSON documents over the same frozen byte-pipe — and gives that one interface two bindings: a native
binding for in-tree components and the byte-pipe binding for out-of-tree ones, held together by a
conformance corpus both must pass.
[ADR 0013](../../decisions/0013-component-hosting-is-an-embedding-capability.md) makes *hosting* a
declared capability of the running embedding, and settles distribution, integrity and sandbox grants.

The JSON Schemas under [`schemas/v1/`](schemas/v1/) are the **specified surface**; this prose defines
their semantics. They follow the Engine Protocol's open-world authoring rules
([protocol spec §2.2](../engine-protocol/spec.md)) in full and are enforced by the same CI checker —
these documents cross the same boundary and face the same version skew.

Evidence: spikes [1.4](../../../spikes/1.4-engine-hosting-plugins/FINDINGS.md) (hosting WASM components:
discovery, sandbox, traps, deadlines, cost), [1.5](../../../spikes/1.5-message-transport-shape/FINDINGS.md)
(the transport primitives, restated role-neutrally), [1.2](../../../spikes/1.2-wasm-embedding/FINDINGS.md)
(the engine as a guest, and the import surface), [1.3](../../../spikes/1.3-subprocess-embedding/FINDINGS.md)
(the stdio framing the out-of-process binding reuses, and the orphan-prevention property that comes with
it), [1.1](../../../spikes/1.1-idl-bakeoff/FINDINGS.md) (why the surface is documents and not types).

## Contents

1. [Scope and conformance](#1-scope-and-conformance)
2. [What a component is](#2-what-a-component-is)
3. [The component pipe](#3-the-component-pipe)
4. [Parts, slots and content](#4-parts-slots-and-content)
5. [The transport interface](#5-the-transport-interface)
6. [The content interface](#6-the-content-interface)
7. [The matcher interface](#7-the-matcher-interface)
8. [The hook interface](#8-the-hook-interface)
9. [Bindings](#9-bindings)
10. [Resolution, distribution and trust](#10-resolution-distribution-and-trust)
11. [Errors](#11-errors)
12. [Versioning and compatibility](#12-versioning-and-compatibility)
13. [Where full symmetry hurts](#13-where-full-symmetry-hurts)

Worked examples — the built-in HTTP transport driven through both bindings, and a third-party CSV
content component from handshake to the actions it substitutes — live under [`examples/`](examples/), validated
against these schemas by `cargo test -p pact_janus_schema_compat`.

---

## 1. Scope and conformance

**MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** are to be interpreted as described in
RFC 2119.

Conformance roles:

- A **component** implements one or more of the four interfaces and answers the operations of each.
- The **engine** loads components, calls them, and is the only caller.
- A **loader** binds a component to the engine: the native, WASM and subprocess bindings of §9.

In scope: component identity and versioning, the pipe and its frames, the handshake and the
contribution vocabulary, the four interfaces' operations and documents, the three bindings and the
conformance rule that keeps them one interface, resolution and distribution, sandbox grants, error
shapes, and the evolution rules.

Out of scope, with owners:

| Question | Owner |
|---|---|
| the shape operators a component operator sits beside, and `admits` | design [2.2](../shape-language/spec.md) |
| the variant space a contributed dimension joins, and how variants are selected | design [2.3](../variant-semantics/spec.md) |
| the plan node grammar, the action vocabulary, and the action each shape operator compiles to | design [2.4](../plan-grammar/spec.md) |
| what a contract records about components it required | design [2.5](../contract-file/spec.md) |
| the frames between host and engine | design [2.1](../engine-protocol/spec.md) |
| **which** hook points exist, their ordering, config schema and secret handling | design 2.7 |
| the subsumption walk that consumes a comparability declaration | design 2.8 |
| CLI surface for listing, pinning and inspecting components | design 5.5 |

The division with design 2.7 is worth stating plainly because it is the least obvious one: **this
document owns the hook *interface*** — how a hook component is called, what it is handed, what it may
change — and **2.7 owns the hook *system***: which points exist, what configures them, how failures at
each point are treated, and how secrets reach them. A hook component is not the only implementation of
a hook point (2.7 also has `exec` and HTTP endpoints); it is the one that goes through this interface.

**What is generally available.** A third party may depend on this specification for **content and
matcher components loaded through the WASM binding** ([ADR 0104](../../decisions/0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md)): the WIT world, the schemas
for `component/*`, `content/*`, `matcher/{apply,compare,prefix,variant-space}` and
`generator/generate`, and their semantics here, the
declaration, the artifact layouts, signing, and the record of what was loaded, all evolving only
additively (§12). Generators (§7.3) and variant dimensions (§7.4) joined it with
[ADR 0119](../../decisions/0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md), and hook components (§8: `hook/invoke` and the handshake's `hook-points`) with
[ADR 0121](../../decisions/0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md). Some of what follows is specified and not yet called on a declared
component: a WASM transport (S5.15). A handshake declaring one fails to load (§3.2). The subprocess binding
(§9.3) is loaded, and is not generally available until staged plan S5.5. The
[component author guide](../../component-author-guide.md) is where an author starts.

## 2. What a component is

### 2.1 Identity

A component has a **name**, a **version**, and implements one or more **interfaces**.

- `name`: `[a-z][a-z0-9-]*`. It is the component's identity and, critically, its **namespace** (§2.4).
- `version`: a semantic version string. Only the major is contract-relevant (§2.3).
- `interfaces`: a non-empty subset of `transport`, `content`, `matcher`, `hook`.

A component is a *package*, not a role: one component may implement several interfaces, and real ones
do — a protobuf component is a content handler *and* a matcher, because the operators it contributes
(`protobuf:enum`) only mean anything against documents it decoded.

### 2.2 The four interfaces

| Interface | Owns | Operations |
|---|---|---|
| `transport` | moving wire traffic in both directions, and mapping it to and from parts | §5 |
| `content` | turning octets into a document and back, for one or more content types | §6 |
| `matcher` | contributed shape operators, plan actions, generators, and comparability | §7 |
| `hook` | doing something at a named lifecycle point | §8 |

Matching and generating are deliberately **one interface, not two**. The shape language requires a
generator's output to be admitted by the shape it generates for (shape spec §3.4); keeping both halves
in one component is what lets the engine check that pair against a single declared authority rather than
hoping two components agree.

### 2.3 Versions and requirements

An interaction names what it cannot be matched without, as `<interface>/<name>` with a major version
floor (contract spec §7):

```json sketch
{ "requires": [ { "component": "content/protobuf", "min-version": 2 } ] }
```

- The requirement names a **role of a component**: "a component called `protobuf` that provides the
  `content` interface, major 2 or above".
- The comparison is against the version the **handshake declares** (§3.2), never against a tag, a
  filename or an OCI reference. What is loaded is what answers.
- Majors only. ADR 0002 made the boundary coarse-grained on purpose, and a contract that pins a patch
  is a contract that breaks on a bug fix it wanted.
- An engine MUST collect the union of requirements across all interactions **before** the run starts
  and fail unsatisfiable ones as `component-unavailable`, naming the requirement (§11.3). A run that
  discovers a missing component at interaction 40 of 50 has already wasted the information it had at
  the start.

### 2.4 The namespace rule

A component's contributed shape operators and plan actions are namespaced by its **name**, not by its
interface: `protobuf:enum`, `json:parse`, `http:status-class` (shape spec §3.5, plan grammar §4.1). Two
consequences, both normative:

- **Names are unique within a resolution scope**, whatever interfaces they implement. Two declared
  components with the same name is a configuration error (`component-conflict`, §11.2), detected at
  resolution and never at first use.
- **An unnamespaced operator or action name is never resolved to a component.** That rule belongs to
  designs 2.2 and 2.4; it is repeated here because it is the rule a component author is most likely to
  want to break, and the engine enforces it at handshake time: a component that declares an
  unnamespaced contribution, or one namespaced with a name that is not its own, fails to load
  (`component-invalid`).

Checking contributions against the component's own name at load time — rather than at use — is what
makes the namespace a real partition instead of a convention.

Six more names are reserved, because the partition has a hole otherwise: **the core action
namespaces** `flow`, `value`, `expect`, `check`, `match` and `legacy` (plan grammar §4.1). Every plan
action is `namespace:name`, so a component called `expect` could contribute `expect:unique` —
indistinguishable from a core action, and colliding with the grammar version that adds one. A component
with one of those names fails to load (`component-invalid`), and the failure names it. A contributed
action's name has exactly one `:`, after the component's own name. Task 8.4 found the hole and ADR 0022
closed it for the families plan grammar v0 had; ADR 0026 made them namespaces and reserved the set.

## 3. The component pipe

### 3.1 Frames

The pipe carries the Engine Protocol's frames (protocol spec §4), with the roles swapped: the **engine
sends `RequestFrame`s and the component answers with `ResponseFrame`s**, each carrying exactly one of
`ok` or `error`. Correlation ids, the `op` naming rule (`<area>/<verb>`), the malformed-frame rule and
the unknown-op rule are all the protocol's, unchanged.

Three rules are specific to this pipe:

- **The engine is the only caller.** A component never initiates a call into the engine. Everything it
  needs arrives in a request body. This is what makes the WASM binding possible at all — spike 1.4
  showed how loudly wasmtime polices instance re-entry — and it is why inbound wire traffic is polled
  rather than pushed (§5.3). A content component that needs the engine's help, to decode content of
  another type inside its own, asks in its answer and is asked again with the engine's (§6.6).
- **There are no event frames.** Streams and events belong to the host-facing protocol (protocol §9);
  the engine is their only producer. Component activity that a host should see — hook outcomes,
  transport progress — reaches the host as engine-emitted events built from operation results.
- **Calls are serial per instance.** A component MUST NOT assume it will be called concurrently, and
  MUST NOT require it. Concurrency is the engine's business, expressed as instances (§3.4).

An `op` this specification does not define, on an interface the component declared, MUST be answered
with `operation-unsupported` naming it — never silence, never a default.

### 3.2 The handshake

The first request on every component pipe is **`component/hello`**. Any other operation before it is
answered with `handshake-required`.

Schema: [`schemas/v1/handshake.schema.json`](schemas/v1/handshake.schema.json).

Request (`ComponentHello`), engine → component:

```json component-hello
{
  "component-protocol-versions": [1],
  "engine": { "name": "janus-engine", "version": "0.1.0" },
  "grants": { "env": [], "fs": [], "network": false },
  "capabilities": { }
}
```

Result (`ComponentHelloResult`), component → engine:

```json component-hello-result
{
  "component-protocol-version": 1,
  "component": { "name": "csv", "version": "1.2.0" },
  "interfaces": ["content", "matcher"],
  "contributes": {
    "content-types": [
      { "media-type": "text/csv",
        "substitutions": { "integer": "csv:integer", "decimal": "csv:number" },
        "degradations": [
        { "code": "numeric-lexical",
          "message": "CSV carries no numeric type; decimal and integer are indistinguishable." } ] }
    ],
    "actions": [ { "name": "csv:integer" }, { "name": "csv:number" } ],
    "operators": [
      { "name": "csv:column", "comparability": "exact" }
    ]
  },
  "capabilities": { "batch-apply": { } }
}
```

- The component picks the first version in `component-protocol-versions` it supports; if it supports
  none it MUST answer `protocol-version-unsupported` with `details.supported`, and the engine reports
  it as a load failure rather than continuing.
- A component writes no plan, so the engine names no plan grammar here (§12.3). The request's
  `plan-grammar-versions` member is deprecated: an engine before ADR 0100 sent it, and a component
  must not depend on it.
- `grants` tells the component what it was given, so it can fail its own handshake usefully rather than
  failing at first use — a component that needs the network and was granted none SHOULD say so here.
- `capabilities` on both sides is the protocol's open capability mechanism (protocol §5.3), used for
  optional operations: a component declaring `batch-apply` accepts more than one value per
  `matcher/apply` call; one that does not gets one value per call.

**The handshake is the only source of truth about what a component provides.** There is no manifest to
agree with it (ADR 0012) — an artifact's metadata may hint at contributions for cataloguing, but the
engine indexes what the running component declared and nothing else.

So what a handshake declares, the engine must be able to call. A declared component that implements an
interface its loader bound nothing for (`transport` through the WASM binding) fails to load
as `component-invalid`, naming what it declared. So does one that contributes `generators`, or declares an
operator's `variant-facet`, without what the engine needs to ask about it (§7.3, §7.4;
[ADR 0104](../../decisions/0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md)). It is refused rather than loaded with part of it silently
unused. A component that implements `hook` and declares no `hook-points`, or declares `hook-points`
without implementing `hook`, fails the same way (§8.2).

### 3.3 Contributions

`contributes` is an object of open vocabularies; a component populates the members its interfaces make
sense of, and the engine ignores members it does not know.

| Member | Declared by | Each entry carries |
|---|---|---|
| `transports` | `transport` | `kind` (the open transport vocabulary: `http`, `message`, …), `roles` (`serve`, `drive`), optional `prepares` (§5.2.1) and `hosts` (§5.3.1) |
| `content-types` | `content` | `media-type` (a media type, a `type/*` pattern, or a structured syntax suffix pattern, `type/*+suffix`), optional `substitutions` (§6.3) and `degradations` (§6.4) |
| `actions` | `matcher`, `content` | `name` (namespaced), optional `lazy` (plan grammar §2.4) |
| `operators` | `matcher`, `content` | `name` (namespaced), `comparability` (§7.5), `variant-facet` (§7.4) |
| `generators` | `matcher` | `name` (namespaced), optional `produces` |
| `hook-points` | `hook` | `point` (design 2.7's vocabulary), optional `changes` (§8.2) |

A `media-type` matches a content type by its essence, its parameters ignored and its case not
significant. `type/*` matches any subtype of `type`, and `*/*` any type. `type/*+suffix` matches a subtype
of `type` that ends in `+suffix`, the structured syntax suffix of RFC 6839: `application/*+json` matches
`application/hal+json` and not `application/json`, which an entry names on its own (ADR 0122). A component
is asked about the content types its entries match and no others, whatever binding reaches it.

Every declared name MUST be namespaced with the component's own name (§2.4). Every entry MAY carry
additional members; the engine ignores what it does not know, and a component MUST NOT depend on an
engine reading an entry member this specification does not define.

### 3.4 Instances, lifetime and deadlines

An **instance** is one live copy of a component. The engine names instances; a component never invents
an identifier. All of these are normative engine behaviour, following spike 1.4 §3:

- **One instance per session by default.** Sessions are the only resource (protocol §7.1) and that rule
  extends inward: a component MUST NOT retain state across sessions, and state that outlives a session
  is a bug in the component. The engine MAY use an instance per call — spike 1.4 measured 5.8 µs with
  `InstancePre`, which is 0.4 % of decoding one 100 KB document — and a component MUST behave
  identically either way.
- **Every call has a deadline.** The engine MUST bound every component call in time (epoch interruption
  for the WASM binding, an engine-side timer with kill escalation out of process) and MUST surface
  expiry as an error value
  (§11.2). A hung component cannot hang a verification.
- **A trap poisons the instance, loudly.** After a trap, timeout or panic the engine MUST NOT reuse the
  instance; it recreates one (spike 1.4: 0.1 ms) and reports the failure as a value. Continuing on a
  half-dead instance is the failure mode this rule exists to make impossible.
- **Out of process, the unit of recreation is the process** ([ADR 0108](../../decisions/0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md)).
  The only way to stop a call in another process is to stop the process, so a timeout or an exit ends
  every instance the process held, and the engine says which (§9.3). An author decides how many instances
  share a process, and so how much one hung call can take with it.
- **`component/shutdown`** (body `{}`) is offered before an instance is dropped where the binding can
  deliver it. A component MUST NOT *require* it: an instance may vanish without notice, and anything
  that must be released — a listening socket, a broker subscription — is released by the interface
  operation that owns it (`transport/stop`) or by the process exiting.

### 3.5 Errors are values here too

A component answers a failure with a `ComponentError` in the frame's `error` member. It never traps,
panics, exits or hangs by design; when it does anyway, the binding converts that into a
`ComponentError` on its behalf (§11.2), so the engine's caller sees one shape. Full taxonomy in §11.

## 4. Parts, slots and content

Three documents cross every interface in this specification, and they are the same documents design 2.5
records and design 2.2 attaches shapes to. Schema:
[`schemas/v1/parts.schema.json`](schemas/v1/parts.schema.json).

**Parts** is a map of part name to part. **A part** is a map of slot name to slot value. **A slot value**
is design 2.5's `SlotValue` — a wrapper carrying `content`, tagged by `encoded` (`json`, `text`,
`base64`), with an optional `content-type`.

```json parts
{ "request": {
    "method":  { "content": "POST" },
    "path":    { "content": "/orders" },
    "headers": { "content": { "content-type": ["application/json"] } },
    "body":    { "content": "eyJpZCI6IDF9", "encoded": "base64", "content-type": "application/json" } } }
```

Normative points:

- **Part and slot names are the transport's and content component's business**, never the kernel's
  (shape spec §3.6, contract spec §5.1). This specification fixes the nesting and nothing else. There
  is no `request`/`response` pair anywhere in it, because a message interaction has neither.
- **Transports carry octets, not documents.** A transport puts a body slot's bytes in `content` with
  `encoded: "base64"` and the declared media type in `content-type`; turning those into a document is
  the content component's job and happens later (spike 1.5 finding 7a). A transport that parses bodies
  has taken a content component's job and will disagree with it eventually.
- **The wrapper is unconditional.** A bare value with a sibling tag would be ambiguous against user data
  that happens to carry that member — the trap contract spec §5.3 refuses, refused identically here.
- **An endpoint descriptor is an open document** (`EndpointDescriptor`): host and port for HTTP, broker
  and topic details for messaging, whatever else a transport needs. It is never assumed to be a URL
  (spike 1.5 finding 1), and the engine passes it to the host unchanged as the `endpoint` of
  `consumer-session/start-transport` (protocol §8.2).

## 5. The transport interface

Schema: [`schemas/v1/transport.schema.json`](schemas/v1/transport.schema.json).

### 5.1 The primitives

Spike 1.5 restated the RFC's transport sketch in role-neutral terms after finding that "start a mock
endpoint / drive requests at a provider" is HTTP-accented and does not survive messaging literally.
What survived is five operations plus a disposition, and every scenario in that spike — HTTP mock, HTTP
verification, message publish, message consume, sync-message both ways — is a composition of them.
`prepare`, which only a kind that declares it answers, came later (§5.2.1), as did a mock the component
hosts itself (§5.3.1):

| Operation | Body → Result |
|---|---|
| `transport/start` | `{ instance, kind, role, options?, exchanges? }` → `{ endpoint }` (`exchanges` for a kind that `hosts` only, §5.3.1) |
| `transport/stop` | `{ instance }` → `{ reply? }` (`reply` for a kind that `hosts` only, §5.3.1) |
| `transport/prepare` | `{ instance, parts }` → `{ parts }` (a kind that `prepares` only, §5.2.1) |
| `transport/send` | `{ instance, parts, prepared-from?, await-reply?, timeout-ms? }` → `{ reply?, output? }` |
| `transport/poll-inbound` | `{ instance, timeout-ms? }` → `{ inbound? }` |
| `transport/reply` | `{ instance, event, parts }` → `{ }` |
| `transport/dispose` | `{ instance, event, disposition }` → `{ }` |

`instance` is engine-assigned (§3.4) and carried by every operation. `role` is `serve` (the component
accepts inbound traffic) or `drive` (it initiates outbound traffic); a transport declares which roles
it supports per kind in its handshake, and MAY support both.

### 5.2 Sending

`send` delivers `parts` and, when `await-reply` is true, waits for the reply and returns it as `reply`.

**Both halves of the reply are optional, and that is the finding, not a convenience.** Fire-and-forget
publication has no response to match; a message-consumer test's whole outbound act is a `send` with no
reply. A transport that cannot honour `await-reply: true` for its kind MUST answer
`operation-unsupported` rather than returning an empty reply, because "no reply expected" and "reply
expected but absent" are different observations about a provider.

`timeout-ms` bounds the send. A transport may have a timeout of its own, configured when it was
started; the HTTP transport's is `timeouts.request-ms` (§5.6). When a send carries `timeout-ms` as
well, the shorter one applies. Verification sends none: how long a provider may take is the drive
instance's configuration, which a host sets (ADR 0035 decision 5). The engine's own call deadline
(§3.4) applies on top of either.

`output` is lines of text for a person to read about the exchange, whatever its verdict. It is not part
of the reply, and nothing scores it. The engine removes terminal control sequences and every control
character but line breaks and tabs, replaces every credential it knows of (§5.8), and reports the
lines on the interaction's result (engine-protocol spec §9.6) and in the run's report
([ADR 0114](../../decisions/0114-a-transport-may-prepare-the-request-hooks-see-and-a-send-may-answer-with-output.md)).

#### 5.2.1 Preparing a request

Some transports build the request themselves, from something that is not one, so there is nothing for a
`before-request` hook (lifecycle-hooks spec §3.3) to change until they have. A kind that declares
**`prepares: true`** has its request built in a call of its own (ADR 0114). For each driven exchange,
once its states are set up:

1. The engine calls `prepare` with the parts it would otherwise have sent.
2. The answer's `parts` are the request. Its `initiating` part (§5.7) is what the hooks at
   `before-request` see, and may change. An answer without that part fails the exchange.
3. The engine calls `send` with `parts`, the request as the hooks left it, and `prepared-from`, the
   parts `prepare` was given.

No hook sees `prepared-from`, so what an exchange is compared with belongs there and never in the
prepared request. A component MUST NOT need to remember anything between the two calls, which different
processes may answer. It MUST ignore a slot of the request that its `prepare` does not answer with: one
hook may be written for several transports. A `prepare` that fails is reported as a failed `send`
is, with no hook run at `before-request` and nothing sent; teardown still runs. A kind that does not
declare `prepares` is never sent `prepare`. An in-tree transport declares it in code (§9.1).

### 5.3 Receiving

`poll-inbound` returns the next arrived traffic, or nothing if none arrived within `timeout-ms`. The
engine drives; the transport never calls in.

```json poll-inbound-result
{ "inbound": { "event": "e-7", "parts": { "request": { "method": { "content": "GET" } } },
               "expects-reply": true } }
```

- `event` is the transport's identifier for this arrival, opaque to the engine, and the one piece of
  state this interface carries (spike 1.5 finding 5). It exists so `reply` and `dispose` can address a
  specific arrival and so results can be attributed to one.
- `expects-reply` says whether this arrival has a reply half at all. HTTP requests do; a consumed
  broker message does not.
- **Correlation is wire business.** Reply topics, correlation ids, partitions and consumer groups stay
  inside the transport; the engine sees parts in and parts out for every kind alike. That is what makes
  an HTTP mock and a sync-message mock literally the same engine loop.

`reply` completes an arrival that has a reply half. `dispose` completes one either way, with a
`disposition` from an open vocabulary — `accept`, `reject`, `release` — and optional `details` saying
why (a `reject` of an arrival that did not match carries its mismatches, §5.7), and it exists because spike 1.5
found the gap: an in-memory broker can drop an unwanted message silently, a real one must acknowledge,
negative-acknowledge or release it for redelivery, and an interface with no way to say which will grow
a broker-shaped hole in Phase 8. The engine MUST dispose of every arrival it polls; a transport whose
kind has no such concept ignores it.

#### 5.3.1 Hosting a mock

Some transports can only be served by a mock of their own, which takes everything it serves before it
listens, matches what arrives itself, and says afterwards what it found. A kind that declares
**`hosts: true`** is served that way ([ADR 0117](../../decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)):

1. The engine calls `start` in the `serve` role with `exchanges`: for each variant the mock serves, the
   `initiating` part (§5.7) a verifier would send, which for a kind that also `prepares` is what it
   would give `prepare`.
   A mock given none is an `invalid-config` error.
2. The mock matches and answers its callers itself. The engine never sends the instance `poll-inbound`,
   `reply` or `dispose`, and sees nothing that arrives.
3. The engine calls `stop` once. The answer's `reply` is what the mock found, as the kind's `answering`
   part, in the form a driven `send`'s reply has. The engine runs each served variant's own plan over
   it, so one reply is the result of every variant the mock served.

`stop` MUST answer with that part, whatever the mock found. If it fails, or answers without the part,
nothing the mock served is verified. `stop` MUST also leave no mock running, even when it fails. The
engine does not keep results between calls, so a mock lost with its process cannot be judged. A serve
instance of any other kind is given no `exchanges`, and the `reply` of its `stop` is ignored. An in-tree
transport declares `hosts` in code (§9.1).

### 5.4 What the transport does not decide

- **Passive vs emissive is not the transport's.** Whether `consumer-session/serve-variant` means "arm
  and wait" or "publish now" is a property of the interaction's transport binding, decided in the
  protocol layer (protocol §7.4, contract §4.3). The primitives are the same either way: passive is
  `poll-inbound` → match → `reply`, emissive is `send`. Spike 1.5 finding 3 is explicit that this
  distinction lands in the protocol, not here, and putting it here would give every transport an
  opinion about test semantics.
- **Matching is not the transport's.** It carries parts; the kernel matches them. A mock the transport
  hosts is the exception (§5.3.1): the kernel reads only what it found.
- **Content is not the transport's** (§4).

### 5.5 Which slots carry content

Only the transport knows which of its slots hold content — octets a content component turns into and
out of documents — and which hold plain values: an HTTP response's `body` is content; its `status` and
its `headers` map are not, although `headers` is as structured a JSON value as any body. The kernel
cannot tell them apart without learning the transport's slot vocabulary, which is exactly the
knowledge B3 keeps out of it (plan task 3.8). So a transport **declares** it, as `content-slots` in its
`TransportContribution` (part name → slot names; HTTP: `{ "request": ["body"], "response": ["body"] }`).
When the engine produces parts for a transport — a reply, or a request it sends — it passes a declared
content slot's value through the content component to encode it, and every other slot as its plain
JSON value. A transport that declares no content slots is handed plain values only.

### 5.6 The built-in HTTP transport's options

The interface leaves a transport's `start` options to the transport. The built-in HTTP transport's
are specified here, because hosts write them, and because its client options are also the broker
descriptor's `client` (engine-protocol spec §8.7). Schema:
[`schemas/v1/http-transport.schema.json`](schemas/v1/http-transport.schema.json); decided by
[ADR 0035](../../decisions/0035-reach-providers-and-brokers-through-one-async-http-client-configured-by-one-document.md).

In the `serve` role the options are `host` and `port` (§5 worked example). In the `drive` role
they are:

- `base-url`, required: an `http` or `https` URL. Its path prefixes every request's path, so it is
  today's verifier's base path.
- `headers`: name to value, added to every request. Each replaces any header of the same name, in
  any case, that the interaction carries; this is today's verifier's `--header`. They are applied
  as the request is sent, after `before-request` hooks, as today's are applied after a request
  filter. Their values are never repeated in a log.
- `client`: the **HTTP client options**, below.

```json http-drive-options
{ "base-url": "https://orders.internal:8443/api",
  "headers": { "X-Tenant": "acme" },
  "client": { "timeouts": { "request-ms": 10000 } } }
```

The HTTP client options say how a client connects. Every member is optional, and a member the client
does not know is ignored, as in every open document.

- `tls.ca-certificates`: PEM text, each item possibly a bundle, trusted beside the platform's roots
  rather than instead of them. `tls.client-certificate`: `{ certificate, key }` as PEM text, presented
  when a server asks for one. `tls.insecure`: accept any server certificate, today's verifier's
  `--disable-ssl-verification`. Certificates and keys are **text, never paths**: the host reads the
  files, so the engine needs no filesystem for them, and a key is never repeated in an event, an
  error or a log.
- `proxy`: absent, or `{ "kind": "environment" }`, uses `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`
  and `NO_PROXY` where the engine runs, as today's verifier and curl do. `{ "kind": "none" }`
  connects directly. `{ "kind": "url", "url", "no-proxy"? }` goes through that proxy, except to the
  hosts `no-proxy` lists, in `NO_PROXY`'s syntax.
- `timeouts.request-ms`: how long a whole request may take, answer included (default 5000 for a
  provider, which is today's verifier's, and 60 000 for a broker). `timeouts.connect-ms`: how long
  connecting may take, the TLS handshake included.
- `http-version`: `"1.1"` (the default: today's verifier speaks only HTTP/1.1); `"2"`, HTTP/2 only,
  by ALPN over TLS and with prior knowledge in the clear; `"negotiate"`, offering both by ALPN over
  TLS and HTTP/1.1 in the clear.
- `retries`: how many times a client that retries tries a request again. The broker client does
  (default 2), and so does an `http` hook (lifecycle-hooks spec §8.4: default 2 at the state points, 0
  elsewhere). A provider request is never retried, because a verification observes the provider's
  first answer.
- `follow-redirects`: `true` (the default, today's verifier's) follows a redirect; `false` answers with
  the redirect itself, so a pact that records a `302` verifies against it, as pact_verifier's
  `follow_redirects: false` has it ([ADR 0132](../../decisions/0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md)).

```json http-client-options
{ "tls": { "ca-certificates": ["-----BEGIN CERTIFICATE-----\nMIIB…\n-----END CERTIFICATE-----\n"],
           "client-certificate": { "certificate": "-----BEGIN CERTIFICATE-----\nMIIC…\n-----END CERTIFICATE-----\n",
                                   "key": "-----BEGIN PRIVATE KEY-----\nMIIE…\n-----END PRIVATE KEY-----\n" } },
  "proxy": { "kind": "url", "url": "http://proxy.internal:3128", "no-proxy": ["localhost", ".internal"] },
  "timeouts": { "request-ms": 10000, "connect-ms": 2000 },
  "http-version": "negotiate" }
```

Options the transport cannot act on (a URL that is not `http` or `https`, a certificate that does
not parse, a version it does not speak) fail `transport/start` with `invalid-config`, naming the
member by pointer (`/client/tls/ca-certificates/0`). Verification starts every target before the
run, so a misconfigured provider fails the call rather than its first request (engine-protocol
spec §8.3).

### 5.7 Which part starts an exchange, and which answers it

The engine matches an arrival and builds a reply, and it drives a provider and scores what comes
back, and each needs to know which part is which. A transport **declares** them, as `exchange-parts`
in its `TransportContribution`: `initiating`, the part an exchange starts with, and `answering`, the
part that answers it. HTTP's are `request` and `response`; a kind with no reply half, such as a
published message, names no `answering` part. The kernel spells no part name of its own (staged plan
S1.7, closing kernel-boundary review findings 8 and 9):

- **Serving.** An arrival is matched against the plan's subtree for the `initiating` part. A match is
  answered with the variant's `answering` part, through `reply`, or, for a kind with none, completed
  with `dispose` and `accept`. A mismatch is completed with `dispose` and `reject`, whose `details`
  carry `{ "mismatches": [...] }`; how a kind says no is the transport's. The built-in HTTP transport
  answers a 500 whose body is the mismatches, as JSON.
- **Driving.** The recorded variant's `initiating` part is sent, and the plan's subtree for the
  `answering` part is scored against the reply. A transport with no `answering` part cannot drive a
  verification, which fails as `component-failed` rather than verify against nothing.

Every transport the engine serves or drives with declares them; an in-tree one does so in code
(§9.1), as it declares its content slots.

### 5.8 Which members carry credentials

A contract is published, and a run's report lands in CI logs, so neither repeats a credential an
interaction carried ([ADR 0074](../../decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)).
Which members carry one is the transport's knowledge, as its content slots are, so a transport
**declares** them, as `credential-members` in its `TransportContribution`: part name → slot name →
member names. The built-in HTTP transport's are the credentials HTTP defines:

```json sketch
{ "request": { "headers": ["authorization", "proxy-authorization", "cookie"] },
  "response": { "headers": ["set-cookie"] } }
```

The engine compares the names ignoring ASCII case. It records each such member's values as a
placeholder in a contract (contract-file spec §5.6), unless a consumer session keeps it, and replaces
every value it finds under one wherever it would appear in a report (engine-protocol spec §8.3). A
transport that declares none has nothing redacted by default; a session can still name members of its
own. An in-tree transport declares them in code (§9.1). The engine reads them from every transport its
scope provides, including one whose kind only a declared component has, and one loaded when a broker's
pact arrived (ADR 0114).

### 5.9 How the built-in HTTP transport presents a header

The `headers` slot is a map of lower-cased name to the header's **field lines**, in the order they
arrived, each as sent, so a header is never split on commas and two field lines are never joined
([ADR 0082](../../decisions/0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md)).
Whether a comma separates the elements of a list or is a character in one value depends on the
header's definition (RFC 9110 §5.6.1), and a shape says which it means, with `http:list` below.

The field lines are the same in every HTTP version, with one exception. HTTP/2 and HTTP/3 let a client
split `Cookie` into crumbs, one field line each, which are joined with `"; "` before the value leaves
the protocol (RFC 9113 §8.2.3, RFC 9114 §4.2.1). A served request's `cookie` is that one line, as
HTTP/1.1 sends it.

`http:list`, which the HTTP component runs as a matcher, as it runs `http:status-class` and
`http:media-type` (§9.1), compares a header as a list. Its member `elements` is the elements expected, in
order. It admits a header whose field lines, joined with commas, split into exactly those elements:
split at each comma outside a quoted string (RFC 9110 §5.6.4), with spaces and tabs around each element
dropped and empty elements ignored. So `a, b`, `a,b`, `a, , b` and the two field lines `a` and `b` are
all `elements: ["a", "b"]`. An element compares exactly, and an absent header fails. An element written that is not
one, because it has a comma outside quotes, whitespace around it or no text, is the
operator's invalid configuration. Its example is the elements joined with `", "`, as one field line.

### 5.10 Which slots tell an exchange's outcomes apart

One operation can answer in kinds that share nothing: an order, or an error document saying there is
none. A recorder that unioned them would make every member of the order optional, so it keeps them
apart, by the value of a slot only the transport knows means "which kind of answer"
([ADR 0086](../../decisions/0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md)
decision 4). A transport **declares** it, as `outcome-slots` in its `TransportContribution`: part
name → slot names. The built-in HTTP transport's is the response's status:

```json sketch
{ "response": ["status"] }
```

A provider-shape session (engine-protocol spec §8.5) records one entry per operation, state names and
outcome value, and writes each outcome slot's value into the entry's selector as `equality`, so a
consumer interaction that recorded that value selects it. A transport that declares none records one
entry per operation and state names. An in-tree transport declares them in code (§9.1).

### 5.11 How the built-in HTTP component compares a path

`http:path`, which the HTTP component runs as a matcher, as it runs `http:list` (§5.9), compares a path
against a path template, as OpenAPI and every router write one
([ADR 0086](../../decisions/0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md)
decision 2). Its member `template` is the template. Each `{name}` in it matches one or more characters
that are not `/`, and every other character matches itself, so `/orders/{id}` admits `/orders/66` and
neither `/orders/` nor `/orders/66/items`, and `/files/{name}.{ext}` admits `/files/report.pdf`. It
admits a path that matches the whole template, compared exactly. A template with a `{` no `}` closes, a
`}` no `{` opens, a parameter with no name, or two parameters with nothing between them is the
operator's invalid configuration. A provider-shape entry's selector writes an operation with it
(subsumption-check spec §2.2), and a consumer's request may use it like any other operator.

### 5.12 A kind's declarations, without its transport

Exchange parts (§5.7), credential members (§5.8) and outcome slots (§5.10) describe what a kind's
parts mean, and none of them is I/O. An embedding that cannot run a transport may still hold them for
its kind
([ADR 0094](../../decisions/0094-hold-what-a-transport-kind-declares-apart-from-the-transport-so-an-embedding-with-none-can-record-it.md)),
and the engine reads them wherever it would read the transport's without sending or receiving
anything: recording a provider shape (engine-protocol spec §8.5) and redacting what it records and
reports. A transport registered for the kind is what declares it, whatever the embedding holds. A
kind held this way is not a transport: no requirement is satisfied by it, and starting one is
`component-unavailable`. The engine's WASM component holds the built-in HTTP transport's
declarations, from the code the transport answers from, so the two embeddings cannot declare
differently.

## 6. The content interface

Schema: [`schemas/v1/content.schema.json`](schemas/v1/content.schema.json).

| Operation | Body → Result |
|---|---|
| `content/decode` | `{ content-type, value, options?, schemas?, embedded? }` → `{ document, degradations?, embedded? }` |
| `content/encode` | `{ content-type, document, options?, schemas?, shape?, embedded? }` → `{ value, embedded? }` |
| `content/compile` | `{ content-type, shape, path, schemas? }` → `{ schemas? }` |
| `content/detect` | `{ value, hint? }` → `{ media-type?, confidence? }` |
| `content/label` | `{ content-type, value, at, schemas? }` → `{ media-type? }` |

`value` in `decode` and `encode` is a `SlotValue` (§4): octets in, octets out. `schemas` is what the
interaction recorded for its slots (§6.3.1).

### 6.1 Decoding is the bytes boundary

`decode` turns a slot's octets into a **document in the shape language's model** (shape spec §2.1) —
JSON values plus bytes — and the shape then applies to *that document*. This operation is the entire
content of the rule that the kernel knows nothing about JSON.

A component that cannot decode answers with an error (§11.1), and the engine fails the interaction. It
never applies a shape to a guess: shape spec §2.2 makes that normative, and this is the operation where
it is enforced ([ADR 0101](../../decisions/0101-a-slot-that-cannot-be-decoded-fails-at-the-slot-a-decodes-losses-are-warnings-and-encode-is-given-the-shape.md)):

- **An error the component produced** is its verdict on the octets. The slot has no document: no plan
  node whose value under test is read from it is executed, and the slot fails once, at its path, with the
  component's message (`could not be decoded as 'text/csv': …`, plan grammar §2.4).
- **An error the binding synthesised** (§11.2) means the component died, not that the octets are wrong. A
  verification fails the variant as `component-failed` (§11.3). A mock has no error to give an arrival,
  so there the slot is undecodable as above, its message saying the component failed.
- **No octets are no document.** An empty slot a component cannot decode is absent, not undecodable, so
  an empty body labelled `application/json` is what a shape that admits no body admits.

A decoded document's objects keep their members in the order the component wrote them, and the engine
keeps that order wherever the document goes; it never compares by it (engine-protocol spec §2.4,
[ADR 0037](../../decisions/0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md)).

Octets whose media type no component claims are not decoded, and not guessed at either: the slot's
document is the octets themselves, the document model's bytes ([ADR 0036](../../decisions/0036-read-text-bodies-through-a-text-component-and-unclaimed-bodies-as-bytes.md)).
A requirement for a content type (§2.3) is still unsatisfied when nothing claims it. Bytes are what a
body nobody can read is, not a component standing in for one. Every engine also has a built-in `text`
component for `text/*`, after JSON, which decodes UTF-8 into a string, and a built-in `form` component
for `application/x-www-form-urlencoded`, after text, which decodes a form into the query slot's model:
an object whose members are arrays of strings, each name once, in the order it first appears
([ADR 0038](../../decisions/0038-read-form-bodies-as-a-query-string-through-a-built-in-form-component.md)).

Every engine also has a built-in `yaml` component, registered before text, for `application/yaml`,
`application/x-yaml`, `text/yaml`, `text/x-yaml` and the `application` and `text` types that end in `+yaml`
([ADR 0136](../../decisions/0136-read-yaml-bodies-through-a-built-in-yaml-component-by-the-core-schema.md)).
A body is one YAML document, read by YAML 1.2's core schema: a mapping is an object, a sequence an array, a
plain scalar what the schema's patterns say (`no` is a string, `0x10` an integer, `100.0` a decimal), any
other scalar a string, a key its text as written, and an alias what its anchor names. A stream of several
documents, a key that is not a scalar or is given twice, and an alias inside its own anchor are
`decode-failed`. A tag outside the core schema, a number with no JSON form and a merge key are read as far as
the document can hold them, each with a degradation: `tag-dropped`, `number-as-text`,
`merge-key-not-merged`. It writes block style, quoting any string a YAML 1.1 or 1.2 reader would take for
something else.

Every engine also has a built-in `xml` component, registered after JSON and before text so `text/xml`
reaches it, for the `application` and `text` types whose subtype is `xml` or ends in `+xml`
([ADR 0039](../../decisions/0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md)).
Its document is keyed by element name. The body is an object with one member, the root element's local
name, holding the root element. An element is an object of:

- `#namespace`, its namespace URI, when it is in one;
- `@<name>`, each attribute's value as a string, in name order. A namespaced attribute is written
  `@{<uri>}<local>`. Namespace declarations are not attributes;
- `#text`, its text as written: every text node joined, a CDATA section as its contents and a
  reference as its character, nothing trimmed. It is absent when that is empty, and when the element
  has child elements and its text is only whitespace, which indents them
  ([ADR 0075](../../decisions/0075-keep-xml-text-as-written-beside-the-text-todays-verifier-reads.md));
- `#trimmed`, its text as today's verifier reads it: each text node trimmed, then joined, where a
  CDATA section and each reference are nodes of their own. It is absent when that is empty. The v1–v4
  compiler and `janus upgrade` compare it;
- `<local name>`, an array of its child elements with that local name, in document order. There is
  one member per name, in the order the names first appear.

Its `encode` writes an element's text before its children: its `#text`, or its `#trimmed` when it has
no `#text`. A CDATA section is written as escaped text. It declares a namespace where it changes, and
writes a number or a boolean as its text. Comments, processing instructions, namespace prefixes
and the order between differently named children are not part of the document.

Every engine also has a built-in `multipart` component for every `multipart/*` type, registered after
form ([ADR 0040](../../decisions/0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md)).
It splits a body at the boundary its content type names. A declared type with no `boundary` takes the
one the slot is labelled with, since the boundary frames the octets and is not part of what the type
declares ([ADR 0047](../../decisions/0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)),
and a body neither names a boundary for does not decode.
Its document is keyed by part name: an object with one member per name, in the order the names first
appear, each an array of the parts with that name in body order, and the parts with no name under `""`.
A part is an object of:

- `headers`, each lower-cased header name with its value as a string;
- `filename`, the file name its `Content-Disposition` gives, when it gives one;
- `body`, its content after a `base64` `Content-Transfer-Encoding` is undone, decoded by the part's own
  `Content-Type` through the session's registry, as embedded content (§6.6): by a component the project
  declares for that type, else the built-in one. A part with no type is text, or bytes when it is not
  UTF-8; a part that is itself multipart is bytes, and so is a part of a type no component claims. It is
  absent when the part's component cannot decode it, except that text a text type cannot decode is bytes
  ([ADR 0103](../../decisions/0103-a-content-component-asks-for-embedded-content-in-its-answer-and-the-registry-decodes-it.md)).

Its `encode` writes each part's body through the registry the same way, writes the boundary its content
type names, or chooses one no part holds and labels the slot with it, and gives a named part with no
`Content-Disposition` one of `form-data`. The order between differently named parts is not part of the
document.

The project also releases a declared component, `protobuf` (`janus-protobuf.wasm`, built from
`components/protobuf/`), for `application/protobuf`, `application/x-protobuf` and
`application/vnd.google.protobuf` ([ADR 0123](../../decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)).
It is not built in: it reads `.proto` files from its `fs` grant (§10.4), each granted directory an import
root, unless a request carries `schemas` (§6.3.1). The content type's `message` parameter names the message,
fully qualified, with or without a leading dot (`application/protobuf; message=.acme.Order`); a type with no
`message` does not decode. Its document is the proto3 JSON mapping, with these differences:

- a member per field, named as the `.proto` names it, in declaration order, not by `json_name`;
- a field with no presence (a proto3 scalar, enum, `repeated` or `map` field) is always a member, holding
  its default when the wire omits it, and a field with presence (a message field, an `optional` one, a
  `oneof` member) is a member only when it is set: the declared degradation `presence-implicit`;
- a 64-bit integer is a number, and a `float` is written at its own shortest precision. `bytes` is base64
  text, since only a whole slot crosses the pipe as octets;
- an enum is its value's name, or its number when unnamed; a `map` is an object keyed by the key's text,
  in key order; non-finite floats are `"NaN"`, `"Infinity"` and `"-Infinity"`; a well-known type takes
  its JSON mapping;
- a field the descriptors do not name is dropped, and the decode reports the degradation `unknown-fields`.

Its `encode` writes a map's entries in key order, and a field with no presence that holds its default not
at all. Its `compile` refuses an unknown message, and an object member naming no field, at its path; and
answers, as `schemas`, the descriptor set of the message's file and its imports, without source info, when
it read them from its grant.

### 6.2 Encoding is how variants become traffic

`encode` is decode's inverse, and it exists because a consumer test must *produce* bodies: each selected
variant's document becomes the octets a mock serves (plan 4.3/4.4). That document's members are in the
order its shape declares them (shape spec §4.3), so a component that writes members in the order it is
handed them serves what the author wrote. When the engine produced the document from a shape, `encode` is given that
shape too, as `shape`: the slot's shape as the interaction declares it, the form `compile` is given. A
component writes from it only what the document cannot say, such as the header row of a CSV document
with no rows, and never what the document is. `shape` is absent when no shape produced the document, and
`encode` must work without it (ADR 0101). `decode(encode(d))` MUST equal `d`
for every document the component's own `decode` can produce. Round-tripping is not a nicety here —
a contract records both the shape and a produced example, and a component whose two halves disagree
records an example its own matcher would reject.

### 6.3 Saying what a value operator means

A content type can change what a shape operator *means* for it. CSV has no types, so every field
decodes as a string, and `integer` of a CSV column means text that spells an integer. The engine's
plan checks `match:integer`, which no string passes. So a content component may say, for each content
type it declares, which of its own actions stands for a value operator: the `substitutions` of its
`content-types` entry (§3.2), an object from a shape operator's name to an action it contributes.

In a slot whose declared type a component decodes, the engine compiles the shape as it compiles any
other, every structure and every variant's pinning included (plan grammar §5.4). Where it would emit
the action a substituted operator compiles to, it emits the component's action instead, with the same
children, and the component's `apply` runs it (§7.2). The component never sees structure, and plan
grammar §5.1's obligation to accept exactly what the shape admits stays the engine's
([ADR 0100](../../decisions/0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md)):

- **Only value operators can be substituted**: `any`, `equality`, `type`, `string`, `number`,
  `integer`, `decimal`, `boolean`, `null`, `regex`, `datetime`, `date`, `time`, `include`, `semver`,
  `not-empty` and `any-of`. A structure is how the engine pins variants, a modifier decides whether a
  value is there at all, and `content-type` reads the arrival's octets, not the decoded document
  (§6.5), so none of those can be.
- **A narrowed form takes its own operator's substitution.** A variant that pins an `any-of` to one
  literal checks it as `equality`, and one that pins a `nullable` to null checks it as `null`, so
  those are the substitutions that apply.
- **Substitutions are checked when the component loads.** Each names an action the component
  contributes (§3.3), and the component implements `matcher`. A substitution for a structure, a
  modifier or `content-type` is refused too. Any of these fails the load as `component-invalid`. An
  operator name the engine does not have is ignored, so a component can name one a newer shape
  language adds.
- **The plan says so.** A slot with substitutions begins with an annotation naming its content type,
  the component and the operators it stands for, so `explain` shows why `csv:integer` is where
  `match:integer` would be.

The component that decodes a slot is the first in the scope that handles its declared type (§6.1),
and its first `content-types` entry matching that type is the one whose substitutions apply.

`compile` is asked for each declared slot's shape when the interaction arrives, and before a
verification starts, of the component that handles the slot, in-tree or declared. Success is its
whole answer, with the schemas it read the slot with (§6.3.1). It MAY fail when the component cannot carry the shape under this content type at all,
and the engine reports `component-unavailable` with `reason: compile-failed`, carrying the
component's error. This lets a component that claims a family of types decline the members it cannot
write: the built-in `text` component claims `text/*` and refuses a shape that admits no string, so a
`text/csv` body of rows still needs a CSV component
([ADR 0036](../../decisions/0036-read-text-bodies-through-a-text-component-and-unclaimed-bodies-as-bytes.md)).

**A component contributes no plan.** Until ADR 0100, `compile` could return a plan fragment that
replaced the slot's whole plan. That made its author a shape compiler, and a fragment, given no
variant, checked every variant against the unpinned shape, so a variant could pass where the engine's
own plan failed it (Phase 9 finding 21). `compile`'s `fragment` and `grammar-version` are deprecated,
and an engine ignores them. Decoding is not a plan step either: the component decodes a slot before
the plan runs, and the plan resolves the document.

#### 6.3.1 Recording what a slot was read with

Some content cannot be read from its octets alone. A protobuf message's field names are in the
descriptors compiled from a `.proto`, not on the wire, and an Avro record is unreadable without the
schema it was written with. Whose schema reads a slot is a contract question: a verifier that read a
provider's octets with the provider's own descriptors would fail a field renamed at its number, which
breaks nothing, and pass one moved to another number, which breaks the consumer. So the consumer's
schemas are recorded with its interaction
([ADR 0123](../../decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)):

- **`compile` MAY answer `schemas`**, an array of `SlotValue`s: what the component needs to read the
  slot as the interaction declares it. Its first `compile`, at `add-interaction`, is given none.
- **The engine records them** in the contract (contract-file spec §5.7): each once, by the SHA-256 of
  its octets, the interaction naming the digests.
- **Every later content request for one of the interaction's slots carries them** as `schemas`:
  `decode`, `encode`, `compile` and `label`, in the consumer's session, in a mock's replies and in a
  verification of the contract, and for content embedded in those slots (§6.6). They are the base64
  octets, in the order of their digests, the form the contract stores them in, wherever they came from.
- **A component given `schemas` reads with them** and not with its grants, and its `compile` answers
  none. So a verifier needs nothing the consumer had: the contract carries it.

A slot no interaction declares, such as an arrival labelled with a type nothing declared, has no
`compile` and no recorded schemas; a component reads it with its grants. A component that answers no
`schemas` records nothing, and every contract written before this section reads as it did.

### 6.4 Declaring degradations

Some content types cannot express distinctions the shape language can make. A CSV has no numeric type;
a binary encoding may have one numeric type where JSON has two lexical forms. Shape spec §4.2 requires
the component to **say so rather than pretend**, and this is where it says it:

- **Statically**, in the handshake (§3.2): a `degradations` entry per content type, each with a code
  from an open vocabulary and a message. `numeric-lexical` — `decimal` degrades to `number` — is the
  worked case.
- **Per decode**, in `decode`'s optional `degradations`, for value-dependent losses, each with the path
  where the loss occurred.

An engine SHOULD surface declared degradations in `explain` output and in verification results. A
component that silently narrows what it can distinguish makes a contract weaker than it reads. A
verification surfaces each per-decode degradation of a reply as a `content-degraded` warning before the
variant's result, located in the interaction: the slot's path, then the component's path inside its
document (engine-protocol spec §9.6, ADR 0101).

### 6.5 Detection

`detect` answers "do these octets look like a type you handle?", for the shape language's `content-type`
operator — the one operator that inspects octets rather than a decoded document (shape spec §4.2).
It is optional; a component that does not implement it answers `operation-unsupported`, and the engine
falls back to the declared media type. Detection MUST NOT be used to *override* a declared content type,
only to resolve its absence: a provider that declares the wrong type is a finding, not a thing to
silently correct. `application/octet-stream` is an absent type, not a declared one, unless it is the type
asked about: it names octets whose type nobody knows (RFC 2046 §4.5.1).

`hint` is the type being asked about. Octets can be of more than one type — JSON is text too — and a
component SHOULD answer the one asked about when the octets are of it. It MUST NOT answer a type they
are not of, whatever is asked. A component whose type has no signature SHOULD answer it only when asked:
the built-in text component says `text/plain` of any UTF-8 text only under a `hint` of it, since
unasked it would claim every body. With no `hint`, the engine is asking what to read the octets as.

So `match:content-type` on a whole slot reads the arrival's own slot, not its decoded document: the
type the interaction declares for it, else the type it arrived labelled with, else what the session's
registry detects from its octets ([ADR 0049](../../decisions/0049-match-a-content-type-against-the-arrivals-own-octets-and-labels.md),
[ADR 0146](../../decisions/0146-detect-a-contracts-content-type-beyond-json-and-read-octet-stream-as-no-type.md)). The registry asks each component in turn and takes the first answer that is the
type asked about, or else the first answer. A v1–v4 `contentType` matcher is the exception, by
specification: it sniffs the octets whatever their label, as today's verifier does.

Every engine has these detectors: `json`; `xml`, for a document with an XML declaration, and for any well-formed
one when an XML type is asked about; `text`, for HTML and scripts, and `text/plain` when asked; and `binary`, which
declares no content type and decodes nothing, for images, documents, archives, audio, video and fonts by
their first bytes.

A member of a slot's document can carry a label of its own: a multipart part's body is decoded by the
part's own `Content-Type`. `label` answers it, asked of the component that decodes the slot, with the
slot's type and octets and a JSON pointer to the member. The built-in multipart component answers a
part's `Content-Type` for its `body` (`/<name>/<index>/body`), and nothing for any other member or for
a part with no type. So `match:content-type` on a member reads its label first, as a whole slot's is
read, and detects from the member as it stands only when it has none, or one that says no type: from its text,
and then from the octets its text is the base64 of, which is how a JSON document carries octets. A member that is
not text has no type
([ADR 0077](../../decisions/0077-match-a-multipart-parts-content-type-against-its-own-label.md)). A
v1–v4 `contentType` matcher still sniffs. `label` is optional: a component whose documents carry no
labels of their own answers `operation-unsupported`, which means the member has none.

### 6.6 Embedded content

Some content holds content of another type: a multipart part's body is JSON, XML or CSV by the part's
own `Content-Type`. The component that decodes the outer octets should not hold a decoder for every type
it may find inside them, and cannot hold one a project declares. So it asks the engine, which decodes
the inner content through the session's registry, every component in the scope, declared ones first
([ADR 0103](../../decisions/0103-a-content-component-asks-for-embedded-content-in-its-answer-and-the-registry-decodes-it.md)).

It asks **in its answer**, never by a call (§3.1):

1. The engine sends `content/decode` as usual.
2. The component answers with `embedded`, a list of the slots it needs decoded, each with an `id` of its
   own choosing, unique in the list, a `content-type` and a `value`. A result carrying `embedded` is a
   question: the engine does not read its `document`, which the component writes as `null`.
3. The engine decodes each through the registry exactly as it decodes a slot whose declared type is that
   `content-type` (§6.3): the first component in the scope that handles it, or the octets themselves,
   as bytes, when none does (§6.1). Each answer is that decode's result, or `{ error }` when the
   component refused or failed.
4. The engine repeats the original request with `embedded`, an object of the answers by id. The
   component answers this one with its result. Asking again is `component-malformed`.

```json decode-result
{ "document": null,
  "embedded": [
    { "id": "0", "content-type": "text/csv",
      "value": { "content": "aWQsc3RhdHVzCjY2LFBFTkRJTkcK", "encoded": "base64", "content-type": "text/csv" } } ] }
```

```json decode
{ "content-type": "multipart/form-data; boundary=b",
  "value": { "content": "LS1iDQpDb250ZW50LURpc3Bvc2l0aW9uOiBmb3JtLWRhdGE7IG5hbWU9InJvd3MiDQpDb250ZW50LVR5cGU6IHRleHQvY3N2DQoNCmlkLHN0YXR1cwo2NixQRU5ESU5HCg0KLS1iLS0NCg==", "encoded": "base64" },
  "embedded": {
    "0": { "document": [ { "id": "66", "status": "PENDING" } ],
           "degradations": [ { "code": "string-only", "path": "$[0].id", "message": "CSV fields are text." } ] } } }
```

What an answer means for the document is the asking component's to say. The multipart component puts a
decoded document where the part's `body` goes, leaves `body` out when the part's component refused it,
and reports an answer's degradations as its own, located where it put the document (§6.4).

`content/encode` asks the same way. Its `embedded` entries carry a `document` (tagged by `encoded`, as
any document is) and an optional `at`, a JSON pointer to where the document sits in the one being
encoded. When the request has a `shape`, the engine encodes each embedded document with the part of that
shape describing the value at `at` (§6.2), found through objects, arrays and the modifiers that wrap
them, and with no shape where no one part does. So an empty CSV part is written as the header row its
shape declares. Octets need no component and are answered as they are. A document of a type no
component writes is answered `unsupported-content-type`. A question's `value` is `{ "content": null }`.

Normative points:

- **The capability.** An engine that answers embedded content says so in `component/hello`'s
  `capabilities`, as `embedded-content: {}`. A component asks only of one that does. An engine without
  it would read a question's placeholder as the answer.
- **Once per request.** One round answers every embedded slot, because each is independent of the
  others. Content inside embedded content is the embedded decode's own business: the component asked to
  decode a part's body asks for what is inside it, in its own round.
- **A bound.** Content embedded more than eight levels below its slot is answered with `{ error }`,
  code `embedding-too-deep` with `source: "engine"`, so a component that finds its own type inside
  itself without end stops.
- **Nothing is retained between the two requests.** The repeated request carries everything the first
  did, so a component may be on a fresh instance (§3.4) and works out again what it asked for. Ids are
  what tie each answer to the question.
- **Every binding, unchanged.** The question and the answers are members of the operation's documents, so
  the WASM world stays as it is (§9.2), the subprocess pipe needs no reverse frame (§9.3), and the
  native binding carries the same members as values (§9.1).

The shape language's substitutions (§6.3) are the slot's: a CSV component's `csv:integer` applies in a
`text/csv` slot, and not to the rows of a `text/csv` part inside a multipart slot, where `integer` is the
engine's own. Staged plan S5.8 is whether they should reach embedded content.

## 7. The matcher interface

Schema: [`schemas/v1/matcher.schema.json`](schemas/v1/matcher.schema.json).

| Operation | Body → Result |
|---|---|
| `matcher/compile` | withdrawn (ADR 0100): no engine asks it |
| `matcher/apply` | `{ action, config?, values }` → `{ results }` |
| `matcher/variant-space` | `{ operator, node, path }` → `{ dimensions }` |
| `matcher/compare` | `{ operator, provider, consumer }` → `{ verdict, reason? }` |
| `matcher/prefix` | `{ operator, node }` → `{ prefix? }` |
| `generator/generate` | `{ generator, config?, context? }` → `{ value }` |

`generator/generate` carries its own operation area while belonging to this interface: an op name says
what the call *is*, and an interface says who implements it. They are one interface for the reason §2.2
gives — a generator's output must be admitted by the shape it generates for, and one declared authority
is what lets the engine check that.

### 7.1 A component operator compiles to its own action

A contributed operator is compiled and executed as a core one is: the engine compiles it into plan
nodes, and the interpreter executes them. A component operator in a shape compiles to the action of
the same name, with two children: the value under test and the operator's members as an object
(plan grammar §5.2). The component's `apply` runs it (§7.2). Nothing about a component operator is
special-cased in the interpreter, and an action a content component substitutes for a value operator
(§6.3) is run the same way.

`matcher/compile`, which asked a component to compile its operator into a plan fragment, is
withdrawn: no engine ever asked it, and a component writes no plan (ADR 0100). Its schema stays,
deprecated.

### 7.2 Batching

`values` is an array of `MatchValue`s and `results` is an array of the same length, in the same order.
A plan's action node becomes an application like this: its **first** child's value is the value under
test, wrapped as a `MatchValue` (`content`, `encoded: base64` for bytes, and the `path` it was resolved
from); any **further** children's values travel as `config.arguments`, in order, because the plan
grammar gives an action node no `config` of its own. A substituted action's arguments are its core
action's (§6.3): `equality`'s and `type`'s example, `regex`'s pattern, a temporal operator's format when
it has one, `any-of`'s literals, and none for the rest. A component operator's action has one argument,
the operator's members (§7.1). This is normative
([ADR 0100](../../decisions/0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md)
decision 4). Batching is in the
interface from day one because spike 1.4 measured the pipe binding at 1.4 µs per call: fine per value at
test scale, and the obvious lever if it ever is not. A component MAY declare the `batch-apply`
capability to accept more than one value per call; without it the engine sends one, and the arrays are
of length 1. The native binding pays neither cost, which is exactly the asymmetry §9.4 makes visible.

Each result is a **plan result document** in design 2.4's result form (`ok`, `value`, `error`) — the
same shape a kernel action produces, so a mismatch from a component is a mismatch, not a special case,
and reaches the user through the same executed plan (spike 1.4 §2). An action that finds several things
wrong with one value, each it can locate inside it, says so with the `error`'s `mismatches`: each a
`message`, located `at` in the component's own words (plan-grammar spec §2.3). The engine reports each
as a mismatch of its own, at the node's path
([ADR 0110](../../decisions/0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md)).
A `value` of octets is tagged `base64`, as a plan value is.

### 7.3 Generating

`generator/generate` produces a value where one must be fresh rather than replayed (shape spec §3.4).
The engine's built-in `pact` generator component answers it (below), and so does a declared component,
for the generators its handshake contributes ([ADR 0119](../../decisions/0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md)). A shape names one by its
namespaced name. A handshake that contributes generators without implementing `matcher` fails to load as
`component-invalid`. `pact` is a built-in's name, so a declared component named `pact` is
`component-conflict` (§2.4, [ADR 0122](../../decisions/0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md)).

**A generator's output MUST be admitted by the shape it generates for.** The engine SHOULD check this
and MUST report a violation as a component error, never as a test failure: a generator producing a value
its own shape rejects is a broken component, and reporting it as a failed interaction sends the user to
debug the wrong thing. This engine checks each declared generator's value against its node, pinned to the
variant. It does not check the built-in ones, which v1–v4 pacts pair with rules of any kind, nor a pact
plugin's bridge's (§9.3.1), whose generators come from the same pacts ([ADR 0120](../../decisions/0120-a-plugins-generators-are-generators-its-bridge-contributes-on-the-shape-they-fill.md)). A value is
filled in before its slot is encoded, so it may be in the shape's own form (`7`) or the form the slot's
content decodes to (`"7"` in CSV): either is accepted. One that neither reading admits is not used. The
recorded value stays, and it is reported as any generator that failed is: a verification warns
`generator-failed`, and a mock logs it.

**A generator on a slot carried as octets fills the whole slot**, which is not decoded first (ADR 0120
decision 3). Only the slot's root node can name one, because there is no document below it. The engine
asks with the slot's octets as `example`, a `MatchValue` encoded `base64`. An answer encoded `base64` or
`text` replaces the slot's octets, and the slot keeps its content type. An answer of any other kind is not
used, and is reported as a failure.

`context` carries what the generator is allowed to know — the variant assignment, values already
produced in this interaction — and its members are an open vocabulary. A generator that needs ambient
state (a clock, randomness) gets it from its own runtime under its grants (§10.4), not from the engine.
Two members are known ([ADR 0034](../../decisions/0034-apply-a-pacts-request-generators-through-a-generator-component-fed-by-state-values.md)):

- **`example`**: the value recorded where the generated one will go. A generator may keep its type, as a
  v1–v4 `RandomInt` generating into a string produces a string.
- **`provider-state`**: the exchange's provider-state values (lifecycle-hooks spec §3.2), what a
  `ProviderState` generator's expression reads. A mock passes its variant's resolved state parameters.
- **`side`**: `provider` when a verifier fills the request it sends, `consumer` when a mock fills its
  reply ([ADR 0048](../../decisions/0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md)). A generator for one side keeps the `example` when asked on the other, as
  `pact:ProviderState` does on the consumer's.

Every engine has one generator component built in, `pact`, a matcher that contributes these generators
and no action, answering for the v1–v4 vocabulary:
`pact:RandomInt`, `pact:RandomDecimal`, `pact:RandomHexadecimal`, `pact:RandomString`, `pact:Regex`,
`pact:Uuid`, `pact:Date`, `pact:Time`, `pact:DateTime`, `pact:RandomBoolean` and `pact:ProviderState`,
each configured by the members a pact gives that generator (its `type` aside). Verifying a v1–v4 pact
applies its request generators through it, and `janus upgrade` names it on the shapes it writes.

### 7.4 Contributing variant dimensions

`matcher/variant-space` lets a component operator contribute dimensions to the variant space (shape spec
§6.6, variant semantics §2.1). An engine asks only about an operator whose handshake entry declares a
`variant-facet`, once for each node that uses it, when an interaction is added and again when a contract
is verified or explained. The same `operator`, `node` and `path` MUST always be answered alike. `node` is
the shape node, and `path` its dimension path (shape spec §6.2). A handshake that declares a facet without
implementing `matcher`, or without contributing an action of the operator's name, fails to load as
`component-invalid` ([ADR 0119](../../decisions/0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md)).

The returned dimensions are shape spec §6.6's documents. Two members of a point say what it means:

- **`members`** is an object laid over the operator's own members while the point is selected, which
  narrows what the operator admits. The engine compiles the operator's action with the narrowed members as
  its one argument (§7.2), so `matcher/apply` needs to know nothing of variants.
- **`value`** is what the node produces while the point is selected. Without one, it is the node's example.

When several dimensions are active, they apply in the order they were returned: a later point's `members`
are laid over an earlier one's, and the last `value` is produced. When variants are selected, the engine
checks each value they produce against the operator narrowed by the same points. One it does not admit is
`component-failed`.

An engine MUST reject an answer that breaks any of these as `interaction-invalid`, naming the operator:

- **The facet is the declared one,** and each dimension's id is `<path>#<facet>`, unique in the interaction.
- **Its `path` is the node's, or one below it.**
- **It has two or more uniquely named points,** and its `default` is one of them.

Two more obligations are this interface's:

- **Point order is minimal-to-maximal.** Variant semantics §3.1 records a component facet's extremes as
  "as the component declares"; this is that declaration, and it needs no extra member — the first point
  is the minimal, the last is the maximal, and the boundary variants take them.
- **Gates must form a forest.** Variant semantics §2.1 notes that no core shape can produce a cycle but a
  component operator could. A gate names a point of a dimension earlier in the same answer. The last
  dimension a set of gates names is the parent, and any other is one of the parent's ancestors. An engine
  MUST reject a contributed dimension set whose gates are not a forest as `interaction-invalid`, naming
  the operator. The component is not told which gates enclose its node, and the engine adds those.

A contract records the shape as written, with each variant's assignment and values. A verifier asks the
component again, and a recorded point that it no longer declares fails its variant as `contract-invalid`,
because compiling it unpinned would check less than the contract records. So what a point means, like what
an operator means, does not change within a major version (§12.2).

An operator that contributes no dimension returns an empty list; that is the common case and the default.

### 7.5 Declaring comparability

The subsumption checker (design 2.8) asks `admits(P) ⊆ admits(C)` and must answer `yes`, `no` or
`unknown` (shape spec §8). For a component operator it can answer nothing on its own beyond the identity
floor. So an operator declares a **comparability class** in the handshake:

| Declared | The checker may | And |
|---|---|---|
| `exact` | decide `yes`/`no` by calling `matcher/compare` | the component MUST implement `compare` |
| `conservative` | answer `yes` on identity and on exactly-wider containers; `unknown` otherwise | `compare` optional |
| `opaque` (or nothing declared) | answer `yes` on identity, `unknown` otherwise | — |

`compare`'s `verdict` is one of the same three values. A component MUST answer `unknown` rather than
guess — shape spec §8's rule that a wrong `yes` is how a checker loses its users applies to components
verbatim, and a component is the party most tempted to be optimistic about its own operator.

A provider that admits a finite set of values (`equality`, `any-of`) against an `exact` or `conservative`
operator is not handed to `compare`: the checker runs the operator's own action on each value, as shape
spec §8 decides one against a conservative core operator. Anything wider goes to `compare`, for the
consumer's operator first, then the provider's
([ADR 0087](../../decisions/0087-compare-the-built-in-components-operators-by-their-own-matchers-and-a-compare-each-declares.md)).
Whatever binding reaches a component, a built-in included (§9.1), the engine reads each operator's
class from the handshake, and the binding forwards `compare`: the native binding answers it in code. An operator declared `exact` or `conservative` is decided by running its own
action, so a handshake that declares one comparable without contributing an action of its name, or
without implementing `matcher`, fails the load as `component-invalid`. A check loads the components a
project declares when it is given them, as `subsumption/check`'s `components` and `janus check --config`
([ADR 0102](../../decisions/0102-a-check-loads-the-components-a-project-declares-and-compares-their-operators-as-their-handshakes-declare.md)).
The built-in HTTP component declares:

| Operator | Class | What its `compare` decides |
|---|---|---|
| `http:status-class` | `exact` | against another class or a set of statuses, by the statuses each admits |
| `http:media-type` | `exact` | against another, whether the consumer's admits the provider's own type; against an `equality` or `any-of`, `no` |
| `http:list` | `exact` | against another, whether the elements are equal; against an `equality` or `any-of`, `no` |
| `http:path` | `conservative` | a template with no parameter as its one path; one with a parameter against an `equality` or `any-of`, `no`; two templates that differ, `unknown` |

Each is `yes` against `any`, and the three string-valued ones against `string`.

### 7.6 Declaring a prefix

A provider shape's entries are told apart by their selectors (subsumption-check spec §2.2), and a
check of a large contract against a large shape would run every entry's selector for every
interaction. The checker narrows the entries it tries by what a selector fixes. An `equality` fixes a
value, and the kernel reads that itself. A component operator fixes what its component says, so a
matcher component MAY answer `matcher/prefix`: given one of its operators and a shape document that
uses it (`node`), the text every value the document admits begins with, or no `prefix` when there is
none. A component that does not implement it answers `operation-unsupported`, which means no prefix.
The checker passes over an entry only when a recorded value is a string that does not begin with
the prefix, so a prefix that is too short costs time and a wrong one changes which entry is selected:
a component MUST answer only a prefix every admitted value really has
([ADR 0096](../../decisions/0096-narrow-the-entries-a-check-tries-by-what-each-selector-fixes-and-a-prefix-an-operator-declares.md)).
The native binding answers it in code (§9.1). The built-in HTTP component answers it for `http:path`:
the template's text before its first parameter, so `/orders/{id}` has the prefix `/orders/` and
`/orders` the whole of itself. A template that begins with a parameter has none.

## 8. The hook interface

Schema: [`schemas/v1/hook.schema.json`](schemas/v1/hook.schema.json).

| Operation | Body → Result |
|---|---|
| `hook/invoke` | `{ point, context, config? }` → `{ outcome, changes?, data? }` |

A hook component is called by a configuration's `run: { kind: component, component: <name> }`
(lifecycle-hooks spec §8.1), naming a component the run declares or one the embedding has built in. Both
out-of-process bindings forward `hook/invoke` (§9.2, §9.3), and a built-in hook component is registered
with the `hook-points` its handshake would declare, so it is held to them as a declared one is
([ADR 0121](../../decisions/0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md)). Hooks run in a verification, so only `verification/verify`'s `components`
are searched for one.

### 8.1 What a hook is handed

`point` is design [2.7](../lifecycle-hooks/spec.md)'s open vocabulary (`before-verification`,
`state-setup`, `before-request`, `produce-message`, `consume-message`, `after-response`,
`state-teardown`, `after-verification`, …). `context` is that design's `HookContext` — an open document
assembled by the engine for the point, carrying the parts in play, the interaction reference, the
variant assignment and the provider state with its parameters — and a component receives exactly what a
script, a command or an HTTP endpoint receives at the same point. `config` is the hook's own configuration from the project config,
already interpolated (2.7 owns interpolation and secret handling; a component receives values, never
templates).

### 8.2 What a hook may change

`outcome` is `ok`, `failed`, `skipped` or — at design 2.7's state points — `unsupported`. `changes` is a map of context slot to replacement value, and
it is governed by declaration, not by trust:

- A hook component declares in its handshake the points it serves, and the context members it may
  change at each (`contributes.hook-points`, §3.3). One that implements `hook` and declares no point
  fails to load (§3.2). A point the engine does not know is ignored.
- The engine calls a component only at a point it declares. A configuration with an entry at any other
  point is refused before the first exchange, as `hook-unavailable` naming the component and the points
  it declares (lifecycle-hooks spec §11).
- The engine applies a change only if the point permits it, the hook's entry lists it, and the
  component's handshake declares it at that point: the entry may narrow the handshake, never widen it
  (lifecycle-hooks spec §4.3). It MUST reject any other change as `hook-change-refused`, naming the
  member and the declaration that left it out, and apply none of the result's changes.

Declaring mutation up front is what makes a hook chain reviewable: a config lists which hooks run at a
point, and each hook's declaration says what it can touch, so "which hook rewrote this header" is
answerable from the configuration rather than by bisecting a run. A hook that only observes declares no
changes and cannot make any.

A `hook/invoke` call's deadline is the hook's own (lifecycle-hooks spec §5.4), its entry's `timeout-ms` or
the point's default, which the context carries as `deadline-ms`; the declaration's `limits.deadline-ms`
does not apply to it. A call past it is the hook's `timed-out` outcome, with the binding's
`component-timeout` as its error.

`data` is opaque hook output surfaced to the host in the `verification/hook` event (protocol §9.6). A
`failed` outcome is a *hook* failure, whose treatment — abort the run, fail the interaction, warn — is
design 2.7's ordering-and-failure semantics, not this interface's.

## 9. Bindings

One interface, three ways of reaching it (ADR 0012). A binding changes how a document travels, never
what the document is: **no operation exists in one binding and not another**, and no operation carries
different members depending on how it is reached.

### 9.1 The native binding (in-tree)

An in-tree component is compiled into the engine and invoked through a Rust trait per interface whose
methods take and return the *same documents as in-memory values*, with no serialisation. It is a
projection of the frame surface, and the projection is specified rather than incidental:

- **One method per operation**, named for the operation, taking that operation's request document and
  returning `Result<ResultDocument, ComponentError>`.
- **The handshake happens too.** An in-tree component declares its contributions the same way, is
  indexed the same way, and is subject to the same namespace check (§2.4). The engine has no privileged
  path to a built-in's capabilities. A built-in answers `component/hello` through the native binding
  with the document a WASM component would answer, in a protocol version the engine offers. An embedding
  registers it by that answer, which the engine checks as it checks a declared component's, and
  everything the engine knows of it is read from there: the content types it is asked about, its
  transport kinds and what they declare, its actions, its operators' comparability, its generators and
  its hook points ([ADR 0122](../../decisions/0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md)). Its version is its own, moving with its document, not with the engine's.
  `engine/hello` lists the built-ins by their handshakes (protocol spec §5.3).
- **Errors are values here too.** A built-in that panics is an engine bug, and the dispatch boundary
  converts the panic to a `ComponentError` exactly as the WASM binding converts a trap. The kernel does
  not distinguish where a component error came from.
- **No back door.** An in-tree component MUST NOT reach into engine state that the frames do not carry.
  The conformance run (§9.4) is what makes this checkable rather than merely asked for.

### 9.2 The WASM binding (out-of-tree, default)

The component exports the frozen byte-pipe world, the same shape ADR 0003 froze for the engine itself.
Its WIT is published as [`wit/component.wit`](wit/component.wit) — package
`pact:janus-component@1.0.0`, world `component`, exporting interface `pipe`:

```wit
call: func(request: list<u8>) -> list<u8>;
```

The package names the pipe, not the protocol: it never changes, because nothing a component says
travels in its type (§3). An author builds against that file; an engine's WASM loader links it.

One request frame in, exactly one response frame out, strictly serial per instance, UTF-8 JSON with no
framing header — the buffer length delimits the frame. There is no negotiated encoding on this pipe in
v1 and no need for one: both parties are the same process.

Normative host obligations, all measured in spike 1.4:

- **Deny by default.** A default WASI context grants nothing: no preopens, no environment, no sockets.
  Grants (§10.4) are explicit additions.
- **Governed imports.** A component's imports MUST be checked against its grants at load; surplus
  imports are a load failure. A component built with `std` will import WASI interfaces it never uses,
  and satisfying them with nothing is why that is harmless — but "harmless" is a property to verify,
  not to assume (spike 1.4 finding 7). The rule, per WASI 0.2 package:

  | Import | Needs | Without the grant |
  |---|---|---|
  | `wasi:io`, `wasi:clocks`, `wasi:random`, `wasi:cli/{stdin,stdout,stderr,exit,terminal-*}` | nothing | linked; stdin is empty, stdout and stderr are discarded or logged by the engine, never a frame channel |
  | `wasi:cli/environment` | nothing | linked with exactly the variables `env` names — none by default |
  | `wasi:filesystem/*` | nothing | linked with exactly the directories `fs` preopens — none by default |
  | `wasi:sockets/*`, `wasi:http/*` | `network: true` | **load failure**, naming the import |
  | anything else (`pact:*` aside, which is the export) | — | **load failure**, naming the import |

  Environment and filesystem imports are what `std` brings whether a component reads a variable or
  not, so refusing them would refuse every `std` component; linking them to nothing is the grant.
  Sockets are refused at load because a component that imports them intends to open one, and a
  refusal at load names the component where a refusal at first use names a body that would not
  parse.
- **Bounded execution.** Epoch interruption with a per-call deadline (§3.4); a `hook/invoke`'s is the
  hook's (§8.2). Each call is a new instance, so a hook component holds nothing between calls.
- **Loud poisoning.** A trapped instance is never reused (§3.4).

### 9.3 The subprocess binding (out-of-process, escape hatch)

A component that needs ambient capability a sandbox exists to deny — raw sockets, a long-lived server,
an existing native client library — runs as a separate process, spawned by the engine, speaking the
same frames over **the Engine Protocol's own stdio framing** (protocol §3.2): a `Content-Length` header
section, then exactly that many bytes of frame; unknown headers ignored; stdout carries protocol frames
and nothing else; logs to stderr.

The RFC names gRPC here, and this specification deliberately does not follow it. Spike 1.3 already
specified, measured and validated this framing for the engine's own subprocess pipe, and three of its
findings transfer to a component process unchanged:

- **The framing client is 30–60 dependency-free lines per language** (finding 6). A component author in
  Go, Java or Python writes a loop, not a service definition, and needs no protobuf toolchain to
  implement an interface whose documents are JSON. gRPC would put a code-generation step between an
  author and their first working component — on the extension path, which is the one path where
  friction is the whole cost.
- **Orphan prevention comes free, as a design property rather than platform code** (finding 2). The
  component treats stdin as its lease on life and MUST exit on EOF, so a killed engine — or a killed
  test runner above it — cannot leave component processes behind. Over gRPC that property has to be
  rebuilt out of process groups, job objects or heartbeats, per platform.
- **Length-prefixed framing is self-synchronising** (finding 6): a malformed body is reported in-band
  and the stream stays in sync, which is exactly the behaviour §11.2 needs when a component starts
  producing garbage rather than failing cleanly.

Normative rules:

- The engine spawns the process from the declaration's `source`: `reference` is the program, `args` its
  arguments, passed as written through no shell, and `cwd` the directory it starts in (§10.2, [ADR
  0108](../../decisions/0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md)).
  A `reference` with no path separator is found on the engine's `PATH`; one with a separator is a path,
  resolved against `cwd`. A `subprocess` source takes no `digest`, `auth` or `signature`: there are no
  bytes to pin and no registry, and a member that is not checked is refused rather than ignored.
- The engine MUST bound every call in time, escalating to a kill when a deadline passes (§3.4), as
  `component-timeout`. A call that is meant to wait, `transport/poll-inbound` or `transport/send` with a
  `timeout-ms`, has that wait added to its deadline, and a `hook/invoke`'s deadline is the hook's (§8.2).
  When the process's stdout closes, every call waiting
  on it fails at once as `component-exited`, not at its deadline.
- The component MUST exit on stdin EOF, and MUST NOT write anything but frames to stdout. An engine
  SHOULD skip what is not a frame and stay in sync; a frame no call can be matched to, while exactly one
  call waits, fails that call as `component-malformed`.
- Correlation is by frame id, as everywhere else. **One process MAY host several instances** — every
  transport operation carries its `instance` (§3.4) — so a component with expensive start-up is not
  obliged to be one process per instance. Out of process the unit of recreation is the process (§3.4):
  the engine ends it on a timeout and starts a new one, handshaken before anything else, for the next
  call. A transport instance lives in the process that answered its `transport/start`, until its
  `transport/stop`. The error that ends a process names the instances it held as `details.instances`,
  and a later call on one of them fails at once as `component-exited` with `details.lost: true`, rather
  than reaching a process that never started it. A new process that introduces itself as another
  component or version fails that call as `component-malformed`.

Two things this binding does not have, stated plainly rather than implied:

- **Only the `env` grant is enforceable.** The component runs with the engine user's authority, so its
  `fs` and `network` grants document intent and nothing more — enforcing them would take per-OS
  sandboxing (seccomp or Landlock, `sandbox-exec`, AppContainer) that this binding does not assume —
  and this specification says so because a sandbox that is announced but absent is worse than one that
  was never claimed. `env` is different, because the engine chooses the process's environment when it
  spawns it: an engine MUST start the component with an empty environment plus exactly the variables
  its `env` grant names (spike 8.3 §2.2, phase-9 finding 19). Two consequences an engine has to handle:
  the program is resolved on the *engine's* `PATH`, since the component's own has none; and on Windows
  `SystemRoot` is always passed, or Winsock does not start.
- **It is the escape hatch, not the second default.** It exists for the cases WASM cannot serve.
  Task 8.3 proved the boundary exists, and the pact-plugins bridge reaches for it
  ([ADR 0106](../../decisions/0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md)),
  because a plugin is a process already. `janus` and `janus-engine` load it (staged plan S5.2b); it is
  opened to third-party authors with its own guide in staged plan S5.5.

On interoperability with today's pact-plugins: what is retained is the *architecture* — an
out-of-process component the engine drives — and not the wire, because the frames differ completely
either way. Keeping gRPC would have bought the transport and not the protocol, at the cost of a second
framing, a code-generation dependency, and an orphan problem this project has already solved. If an
existing gRPC plugin ecosystem ever needs bridging, a shim process speaking both is a smaller thing
than a second specified pipe. `grpc` remains available as a loader name should evidence ever demand it
— the vocabulary is open (§10.1) — but v1 specifies one out-of-process pipe. Today's plugins are
bridged by exactly such a shim (§9.3.1).

#### 9.3.1 A pact-plugins bridge

`janus-plugin-bridge` serves one of today's pact-plugins as a component reached through this binding
([ADR 0106](../../decisions/0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md),
[ADR 0109](../../decisions/0109-a-bridged-plugins-content-matcher-is-one-compare-contents-action-and-its-catalogue-a-handshake-capability.md),
[ADR 0113](../../decisions/0113-a-plugins-field-level-rule-and-generator-are-its-bridges-match-field-and-generate-field-on-one-value.md)).
It lives in `plugin-bridge/`, a workspace of its own, so the plugin driver's gRPC stays out of every
engine. A bridge is declared once per plugin, named `pact-plugin-<name>`, with the plugin's name and
version as its arguments, and granted what the plugin driver reads from its environment:

```json component-config
{ "components": [
    { "name": "pact-plugin-csv",
      "source": { "kind": "subprocess", "reference": "janus-plugin-bridge", "args": ["csv", "0.1.0"] },
      "grants": { "env": ["PACT_PLUGIN_DIR", "PACT_DO_NOT_TRACK"] },
      "limits": { "deadline-ms": 30000 } } ] }
```

The version may be left out, and the newest installed is then loaded, which only a consumer test asks for
(ADR 0118). The bridge loads the plugin at the handshake and answers with its catalogue translated. Its version is
the loaded plugin's. It implements `matcher`, and `transport` when the plugin registers a transport, and
contributes only what it answers: the actions `<component>:compare-contents` and
`<component>:configure-contents` when the plugin registers a content matcher, `<component>:generate-content` for a content generator, for each transport a kind of
the entry's key, driven, with `<component>:verdict`, and `<component>:match-field` and
`<component>:generate-field` for a plugin of interface version 2 that registers a field-level `matcher` or
`generator` (below). `generate-content` and `generate-field` are also contributed as **generators** of the
same names, which a contract's shapes name and `generator/generate` answers ([ADR 0120](../../decisions/0120-a-plugins-generators-are-generators-its-bridge-contributes-on-the-shape-they-fill.md)).
Every catalogue entry is described under the
**`pact-plugin` capability**, which is how the engine learns which bodies a plugin compares, from the
plugin:

```json component-hello-result
{
  "component-protocol-version": 1,
  "component": { "name": "pact-plugin-csv", "version": "0.1.0" },
  "interfaces": ["matcher"],
  "contributes": { "actions": [ { "name": "pact-plugin-csv:compare-contents" },
                                { "name": "pact-plugin-csv:configure-contents" },
                                { "name": "pact-plugin-csv:generate-content" } ],
                   "generators": [ { "name": "pact-plugin-csv:generate-content" } ] },
  "capabilities": {
    "pact-plugin": {
      "name": "csv", "version": "0.1.0", "interface-version": 2,
      "bridge": { "name": "janus-plugin-bridge", "version": "0.1.0" },
      "catalogue": [
        { "type": "content-generator", "key": "csv", "content-types": ["text/csv", "application/csv"],
          "action": "pact-plugin-csv:generate-content", "generator": "pact-plugin-csv:generate-content",
          "values": { "content-types": "text/csv;application/csv" } },
        { "type": "content-matcher", "key": "csv", "content-types": ["text/csv", "application/csv"],
          "action": "pact-plugin-csv:compare-contents",
          "configure": "pact-plugin-csv:configure-contents",
          "values": { "content-types": "text/csv;application/csv" } }
      ]
    }
  }
}
```

A catalogue entry's `type` is the driver's name for it (`content-matcher`, `content-generator`,
`transport`, `matcher`, `interaction`, `generator`), its `values` are the plugin's own, `action` names what
an entry is reached through when the bridge serves it, `generator` the generator a contract names for a
`content-generator` or `generator` entry, and a transport it drives names its `kind`; the
others are described and not contributed: an `interaction` entry, whose kind the engine's v1–v4 reader
knows, and a version 1 plugin's `matcher`, which no driver ever called. Each of `content-types` is a
**pattern**, claimed as pact-plugin-driver claims it: a regular expression, anchored at both ends, over a
media type's type and subtype with any suffix, parameters stripped (`text/csv` claims
`text/csv;charset=utf-8`).

`compare-contents` is a plugin's content matcher applied to a whole body. The value under test is the
actual body's octets. Its one argument says what a pact says about the body:

| Member | |
|---|---|
| `content-type` | required: the expected body's, as the pact records it, parameters included. It selects the content matcher. |
| `expected` | the expected body, a `MatchValue`; absent when the pact has none |
| `actual-content-type` | the actual body's; the expected one's when absent |
| `rules` | the pact's rules for the body, in the v4 pact form, keyed by path as the pact writes them |
| `allow-unexpected-keys` | `false` when absent |
| `plugin-configuration` | `interaction` and `pact`: what today's verifier hands the plugin, the interaction's configuration for it (for the part compared, when kept by part) and the pact metadata's |

```json matcher-apply
{
  "action": "pact-plugin-csv:compare-contents",
  "values": [ { "content": "Bob,many,2026-11-26\n", "encoded": "text" } ],
  "config": { "arguments": [ {
    "content-type": "text/csv;charset=utf-8",
    "expected": { "content": "Name,100,2000-01-01\n", "encoded": "text" },
    "rules": { "column:2": { "combine": "AND", "matchers": [ { "match": "number" } ] } },
    "plugin-configuration": { "interaction": { "csvHeaders": false }, "pact": {} }
  } ] }
}
```

The answer is one result. Mismatches are one `error`, whose message names each, prefixed by where the
plugin located it, and whose `mismatches` keep each whole, located `at` in the plugin's words; the engine
reports each as a mismatch of its own (§7.2, ADR 0110). Whatever the plugin answered is
read as the driver reads it for today's verifier, so a content-type mismatch, the plugin's own error
string and a failure the plugin answered the call with are mismatches:

```json matcher-apply-result
{
  "results": [ {
    "status": "error",
    "message": "row:    1, column: 1: Expected 'many' to match a number",
    "mismatches": [ { "message": "Expected 'many' to match a number", "at": "row:    1, column: 1",
                      "expected": "100", "actual": "many" } ]
  } ]
}
```

A content matcher also configures an interaction's contents, through `<component>:configure-contents`,
which its catalogue entry names as `configure`
([ADR 0115](../../decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)).
The value under test is what a consumer test wrote, an object, and the one argument names the
`content-type`. The result is the plugin's `ConfigureInteraction` answer as a `value`, or an `error`. The
answer's `contents` lists each content, and its `plugin-configuration`, when there is one, has
`interaction` and `pact`. Each content has its `part`, as the plugin names it, and, when the plugin gave
them:

| Member | |
|---|---|
| `contents` | the body: `content`, base64, its `content-type`, and its `hint` (`text`, `binary` or `default`) |
| `rules`, `metadata-rules` | by path, the rules that must all hold, each a `type` and its `values` |
| `generators`, `metadata-generators` | by path, one `type` and its `values` |
| `metadata` | the message's metadata |
| `plugin-configuration` | `interaction` and `pact` |

```json matcher-apply
{
  "action": "pact-plugin-matt:configure-contents",
  "values": [ { "content": { "response": { "body": "world" } } } ],
  "config": { "arguments": [ { "content-type": "application/matt" } ] }
}
```

A content generator is the action `<component>:generate-content`, which fills a whole body as the
plugin's `GenerateContent` does: the value under test is the body as the pact records it, and the one
argument names its `content-type`, its `generators` in the v4 pact form, the plugin's
`plugin-configuration` (`interaction`, the interaction's whole configuration for the plugin, and `pact`)
and the `test-context` the generators read. Its result is the generated body, a `value` of octets, or an
`error` when the plugin could not generate one.

As the generator `<component>:generate-content`, the same body is the request's `context.example`, a
`MatchValue` of octets (§7.3), and its `config` is the action's argument without `test-context`, which is
the request's `context.provider-state`. The answer is the generated body, encoded `base64`. The plugin is
asked as the driver asks it, with no test mode on either side.

A plugin's **transport** is a transport kind the bridge drives
([ADR 0111](../../decisions/0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md)),
contributed as the entry's key (`grpc`) with `roles: ["drive"]` and exchange parts `request` and
`response`; its catalogue entry names the `kind` and the `action`, `<component>:verdict`. The plugin, not
the engine, builds the request, makes the call and compares the answer, as it does for today's verifier,
in the same two calls: `PrepareInteractionForVerification` and `VerifyInteraction`, each with the context
today's verifier builds (`host`, `port`, `providerState`). The kind `prepares` (§5.2.1), so a
`before-request` hook is between them, where today's request filter is
([ADR 0114](../../decisions/0114-a-transport-may-prepare-the-request-hooks-see-and-a-send-may-answer-with-output.md)).
A drive instance's options say where the provider is: `host` and `port`, else `base-url`'s host and port,
and `headers`, which are added to the request's metadata.

`prepare` is given a `request` part of three plain JSON slots: `pact`, the v4 pact holding the one
interaction, with the pact's metadata; `key`, its key there; and `provider-state`, the exchange's
provider-state values. Its answer is the request the plugin prepared, with the instance's `headers` in
its metadata, as a `request` part of:

| Slot | |
|---|---|
| `metadata` | the metadata values that are JSON, by name; always there |
| `binary-metadata` | the metadata values that are octets (gRPC's `-bin` keys), by name, each base64 text; always there |
| `body` | the request's octets, labelled with the plugin's content type; absent when it has none |

```json sketch
{ "parts": { "request": {
    "metadata": { "content": { "request-path": "/area_calculator.Calculator/calculateMulti" } },
    "binary-metadata": { "content": {} },
    "body": { "content": "CgwSCg0AAEBAFQAAgEA=", "encoded": "base64", "content-type": "application/grpc" } } } }
```

`send` hands the plugin the request it was given, the hooks' changes included, with the pact from
`prepared-from`. A name in both metadata slots, a `binary-metadata` value that is not base64 text and a
`body` that cannot be read as octets are `invalid-config`. It replies with one slot, the `response`
part's `verdict`, and the plugin's output lines are its `output`, as the plugin wrote them:

```json sketch
{ "reply": { "response": { "verdict": { "content": {
    "ok": false,
    "mismatches": [ { "message": "Expected message 'AreaResponse' but was missing or empty", "at": "$" } ],
    "errors": [] } } } },
  "output": [ "Given a Calculator/calculateMulti request ... [FAILED]" ] }
```

The bridge declares the `authorization`, `proxy-authorization` and `cookie` members of the request's
`metadata` as credentials (§5.8).

`<component>:verdict`'s value under test is the `verdict` slot: `ok` is `ok`, and otherwise the result is one
`error` whose `mismatches` are each of the plugin's mismatches, located `at` its path, and each of its
errors, unlocated. A plugin that answers either call with an error is that operation's `transport-failed`,
with the plugin's message; one the bridge cannot reach is `unavailable`, as for any call.

The kind `hosts` its mock (§5.3.1, [ADR 0117](../../decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)).
A `serve` instance is the plugin's own mock, in the plugin process that configured the interactions,
because a plugin may serve what it remembers of them. Each of `exchanges` is a `request` part with the
same `pact` and `key` slots, and the mock is given one v4 pact: every exchange's interaction, in order,
with the configurations of the plugins they name merged. As `pact_ffi` starts one, it has no TLS. Its
options are `host`, resolved to an address (default `127.0.0.1`), `port` (default `0`, any free port) and
`transport-config`, an object the plugin is given as `transport_config` in its test context, as pact-jvm
gives it one ([ADR 0118](../../decisions/0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md)). The test context is otherwise empty. Its endpoint is `host`, `port` and the plugin's `base-url`. A plugin that answers
`StartMockServer` with an error is `transport-failed`.

`stop` calls `GetMockServerResults` and then `ShutdownMockServer`. Some plugins forget what a mock found
once it is shut down, and the MATT plugin's shutdown says all is well whatever was found, so the results
are the first call's or, when it found nothing, the second's. They are the reply's `verdict`: each
mismatch `at` the plugin's path, with any `expected` and `actual`, and each error. It is `ok` when there
are no results. If either call fails, so does `stop`.

A plugin's **field-level** matching rule and generator (pact-plugins' proposal 006, a plugin of interface
version 2: the `creditcard` example registers both, keyed `creditcard`) are reached one value at a time,
through `MatchField` and `GenerateField` (ADR 0113). A rule or generator is named by its entry's key, or by
a longer form of the catalogue key ending in it (`matcher/creditcard`, `plugin/creditcard/matcher/creditcard`),
as the plugin driver resolves one.

`<component>:match-field`'s value under test is the value the rule applies to, read from where its path
says. It has two arguments: the value the pact records there, and an object naming the `rule` (its name in
the pact), its `values` (the rule's configuration, as the pact writes it beside the name), the
`mismatch-type` (the part the value came from, as today's verifier names it: `body`, `header`, `query`,
`metadata`, `path`, `status`) and, for a value inside a part, the part's `root`. The plugin is handed the
value's path as a pact writes it, its plan path with the root taken off, and no path for the request path
or the status; no plugin configuration, and an empty test context, as today's verifier hands it:

```json matcher-apply
{
  "action": "pact-plugin-creditcard:match-field",
  "values": [ { "content": "4111111111111112", "path": "$.response.body.card.number" } ],
  "config": { "arguments": [
    "4111111111111111",
    { "rule": "creditcard", "values": { "brand": "visa" }, "mismatch-type": "body", "root": "$.response.body" }
  ] }
}
```

A contract's operator has one object, so the action also takes that object alone, with the recorded
value as its `expected` ([ADR 0115](../../decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)).

The answer is `ok` when the plugin found nothing, and otherwise one `error` whose message is what the plugin
said, its mismatches joined with `, ` as today's verifier joins them, or its error when it could not apply
the rule (an unknown `brand`). When it found several, or located one elsewhere, the result's `mismatches`
keep each, `at` the plugin's path:

```json matcher-apply-result
{
  "results": [ {
    "status": "error",
    "message": "Expected a credit card number, but '4111111111111112' fails the Luhn check (its last digit is not a valid check digit)"
  } ]
}
```

`<component>:generate-field`'s value under test is the example the generated value replaces, and its one
argument names the `generator` (its `type` and `values`), the `path` it fills as a pact writes it, and the
`test-context`, the exchange's provider-state values; the plugin is asked in the provider's test mode. Its
result is the generated value as a `value`, octets taken as their text, or an `error` when the plugin could
not generate one. A name no entry of the plugin's has is the value's `error`, in today's verifier's words.
As the generator `<component>:generate-field`, its `config` is `generator` and `path`, the example is the
request's `context.example`, the test context its `context.provider-state`, and the test mode its
`context.side`: the provider's for `provider`, the consumer's for `consumer`, so a mock can fill one (ADR
0120 decision 1).

A run uses a bridge for a v1–v4 interaction that needs its plugin (ADR 0110). The legacy compiler
compiles a body the verifier compares, whose type a `content-matcher` entry claims, to that entry's
`action`, with the argument above built from the pact, and a request body with generators, whose type a
`content-generator` entry claims, is filled by that entry's `action` before it is sent. An interaction
carried over a transport a `transport` entry's key names is driven through that entry's `kind`, its plan
the entry's `action` on `$.response.verdict` and nothing else (ADR 0111); with no binding of the kind, the
instance is started with the run's first binding's options, the provider's. A matching rule the pact gives
a name no core rule has compiles to the `action` of the `matcher` entry it names, on the value at its path
(on an object or an array too, and whether or not it cascaded there, as today's verifier applies one), and a
request generator of such a name is filled through the `generator` entry's `action`; an interaction with one
no bridge for its plugins provides is refused by its name. A run whose host says how to
start the bridge (engine-protocol spec §8.3's `options.plugin-bridge`) declares one for each plugin a pact
names, and for each plugin a contract's interactions name. A contract records `compare-contents`,
`match-field` and `verdict` as operators, and an exchange's `pact` and `key` as its request
(contract-file spec §7.1).

An action the bridge did not contribute is `unknown-action`, a content type none of the plugin's content
matchers or generators claims is `unsupported-content-type`, an argument it cannot read is `invalid-config`, and a
plugin that cannot be loaded is `unavailable` at the handshake, with the driver's causes as its `chain`.
The plugin lives as long as the bridge's standard input. A plugin the call cannot reach (no connection,
or gRPC's `Unavailable`, `Cancelled` or `DeadlineExceeded`) is not a mismatch, since nothing about the
provider's body is known: that call is `unavailable`, and the bridge exits once it has answered, so the
engine's next call starts a new bridge and a new plugin (§3.4).

### 9.4 Dual-binding conformance

This is the mechanism that makes "built-ins implement exactly these interfaces" a fact rather than an
intention (ADR 0012 decision 4).

A **component conformance corpus** is a set of cases, each a sequence of `(op, body)` calls with
expected results, expressed in the same documents as the frames. Schema:
[`schemas/v1/conformance-case.schema.json`](schemas/v1/conformance-case.schema.json). Rules:

- Every in-tree component MUST be runnable through the WASM (or a serialising in-process) binding as
  well as the native one, in tests.
- CI runs the corpus through both bindings and requires **identical results** after canonicalisation.
- A case that can only be expressed in one binding is not a conformance case; it is a report that the
  interface has split, and ADR 0012's tripwire (a) fires.

The corpus grows with the golden corpora of plan task 3.7 and is the second thing a third-party
component author runs after reading this document — the first being the handshake.

How a case is read ([ADR 0105](../../decisions/0105-run-each-components-conformance-cases-through-every-binding-it-is-reached-by.md)):

- An `ok` is matched member-wise. A member the case does not mention is not constrained, an array is
  matched in order and must be as long, and a number's kind is how it is written. An `error` is matched
  on its `code` and on every other member it names except `message`. A call with no `expect` asserts only
  that the bindings agree.
- Every binding must answer every call with the same whole document, members the case does not mention
  included.
- Calls in a case share no state. A component that asks for embedded content (§6.6) takes two calls: the
  question, and the request repeated with the answers the case gives.

The built-in components' cases are `corpora/components/<component>/`, run through the native binding and
a **serialising in-process** one: the component behind real frame bytes, reached by the WASM binding's own
client (`serialising`). `janus component check <component.wasm> <cases>...` runs a component's cases
through the WASM binding, the one a run loads it with. A case of `generator/generate` can assert its
errors and that it answers a `value`, but not which value, since each is fresh, unless its configuration
leaves one value to choose. Each built-in's handshake is a case, `<component>/hello.json`, asserting its
whole `component/hello` document (§9.1,
[ADR 0122](../../decisions/0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md)).

## 10. Resolution, distribution and trust

### 10.1 Hosting is a capability

Per [ADR 0013](../../decisions/0013-component-hosting-is-an-embedding-capability.md), the engine
declares which loaders the running embedding has, in the `engine/hello` result (protocol §5.3):

```json capability
{ "components": { "loaders": ["in-tree", "wasm", "subprocess"],
                  "in-tree": [ { "name": "http", "version": "1.0.0", "interfaces": ["transport", "matcher"] },
                               { "name": "json", "version": "1.0.0", "interfaces": ["content"] } ] } }
```

`in-tree` lists the components compiled into the embedding, each by the name, version and interfaces
its own handshake declares (§9.1), in name order: what a requirement is satisfied by without a
declaration, and what no declaration may be named.

The WASM-guest embedding declares `["in-tree"]` — an engine that is itself a WASM component cannot host
WASM components, because there is no runtime with code generation inside a `wasm32-wasip2` guest. A host
learns this from the handshake rather than from a failure at interaction 40. A requirement that no
available loader can satisfy is `component-unavailable`, naming the requirement and the loaders present
(§11.3).

### 10.2 Declaration

Components are **declared**, never discovered. An engine that goes looking for something to satisfy
`content/protobuf` is an engine whose runs are not reproducible. Schema:
[`schemas/v1/component-config.schema.json`](schemas/v1/component-config.schema.json).

```json component-config
{ "components": [
    { "name": "csv",
      "source": { "kind": "oci", "reference": "ghcr.io/pact-foundation/janus-csv:1.2.0",
                  "digest": "sha256:9f2c…" },
      "grants": { "env": [], "fs": [], "network": false },
      "limits": { "deadline-ms": 10000 } } ] }
```

`source.kind` is an open vocabulary: `oci`, `file` (a local `.wasm`, for development and for task 8.1),
`subprocess` (a program the engine spawns, with its `args` and `cwd`, §9.3):

```json component-config
{ "components": [
    { "name": "csv",
      "source": { "kind": "subprocess", "reference": "node", "args": ["components/csv.mjs"] },
      "limits": { "deadline-ms": 10000 } } ] }
```

A `file` reference is resolved against the configuration file's directory by the loader (design 2.7
§7.1), so the engine receives an absolute path. A `subprocess` source's `cwd` is resolved against it
too, and is that directory when the source names none, so a path among its `args` means the same from
wherever a run starts ([ADR 0108](../../decisions/0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md)).
So is each `fs` grant's `path` (§10.4), such as the directory of `.proto` files a protobuf component
compiles ([ADR 0123](../../decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)).
A `digest` on a `file` source is the SHA-256 of the file's bytes and is checked before instantiation
exactly as an OCI manifest digest is (§10.3). Where this configuration file lives and how it merges with the rest
of a project's configuration is design 2.7's business — it shares a file with hook configuration — and
this specification owns only the component entries.

### 10.3 OCI artifacts and integrity

An out-of-tree WASM component is distributed as an OCI artifact: an artifact type identifying it as a
Janus component, a config blob carrying its name and version, and one layer carrying the `.wasm`
([ADR 0021](../../decisions/0021-a-component-artifact-is-its-own-type-and-a-pin-is-fetched-by-digest.md)).
Concretely, an OCI image manifest (`application/vnd.oci.image.manifest.v1+json`) with:

| Member | Value |
|---|---|
| `artifactType` | `application/vnd.pact.janus.component.v1` |
| `config.mediaType` | `application/vnd.pact.janus.component.config.v1+json` — also the artifact type, to a reader that predates OCI 1.1's `artifactType` |
| config blob | `{"name": …, "version": …}`, as the component's handshake declares them |
| the layer | exactly one with `mediaType` `application/wasm`; other layers are ignored |

A manifest is a Janus component's when its config media type is the one above and its `artifactType`,
if present, agrees.

A loader also accepts the [CNCF Wasm OCI artifact layout](https://tag-runtime.cncf.io/wgs/wasm/deliverables/wasm-oci-artifact/),
which `wkg oci push` publishes
([ADR 0098](../../decisions/0098-accept-a-component-published-in-the-cncf-wasm-layout-recognised-by-the-pipe-its-config-says-it-exports.md)):
config media type `application/vnd.wasm.config.v0+json` and exactly one `application/wasm` layer.
Such an artifact is a Janus component's when its config's `component.exports` names the pipe
(`pact:janus-component/pipe@1.0.0`, §9.2). The loader reads the config before it fetches the layer, and
refuses as `not-a-component` a config with no `component` (a module), or one whose exports do not
include the pipe, naming what it exports. The CNCF layout defines no `artifactType`, and its config
carries no name or version, so the handshake alone says which component it is.

Anything else — a container image, an image index, a manifest with no `application/wasm` layer or with
two — fails the load as `not-a-component`, naming what it is, before any blob is fetched.

The config blob says which component the artifact is so that a registry, a broker or a person can know
without running it. It is **not** a second source of truth: the handshake remains the only one (§2.3,
ADR 0012), and a publisher SHOULD write the config from the handshake rather than by hand
(`janus component push` does). A loader MUST compare the config's `name` and `version` with what the
handshake declares, and fail the load as `artifact-mismatch` when they differ — an artifact that
describes itself falsely has misinformed everyone who read the description. An artifact in the CNCF
layout says neither, so there is nothing to compare.

Resolution is:

1. resolve the reference (registry, repository, tag or digest) — **with a digest declared, by that digest
   alone**: the tag is then a label, never consulted, so a tag that moves cannot change what runs;
2. if a `digest` is declared, the fetched manifest's bytes MUST hash to it, or the load fails —
   before any bytes are instantiated. Every blob MUST hash to the digest, and be the size, its
   descriptor gives. A digest is computed from the bytes received, never taken from a registry header;
3. cache content-addressed by digest, so a second run of the same pinned component fetches nothing. A
   cached blob is re-hashed when read, and one that no longer matches is discarded and fetched again;
4. instantiate, handshake, index contributions (§3.2), check the namespace rule (§2.4), and check the
   artifact's config against the handshake;
5. check declared component versions against requirements (§2.3).

A declaration's `digest` and a digest written in its `reference` (`…@sha256:…`) must agree; either is the
pin. A declaration with a tag and no digest resolves the tag on every run; CI SHOULD pin digests, because
a tag is a name and a digest is the artifact. A reference names a tag or a digest — no `latest` is
implied, because a component resolved from a tag nobody wrote down is a component nobody chose. v1 accepts
`sha256` digests only.

The rest is the loader's, and v1's is deliberately minimal: loopback registries (`localhost`,
`127.0.0.1`, `[::1]`) are reached over plain HTTP and every other over HTTPS; a registry's `Bearer`
challenge is answered with a token from its token service, and a `Basic` one with credentials.

The credential is the declaration's `source.auth`, and a run's loader presents no other
([ADR 0052](../../decisions/0052-declare-a-components-registry-credential-in-its-source.md)):

```json component-config
{ "components": [
    { "name": "csv",
      "source": { "kind": "oci", "reference": "ghcr.io/acme/janus-csv:1.2.0", "digest": "sha256:9f2c…",
                  "auth": { "kind": "basic", "username": "${REGISTRY_USER}",
                            "password": "${REGISTRY_TOKEN}" } } } ] }
```

It is written with `${VAR}` references, which the host's loader interpolates as it does every member
(design 2.7 §7.1), so a run depends on its configuration and not on the environment of the process
hosting the engine, and two runs of one document differ in whether they start only by what the document
names. It takes the broker descriptor's shape (engine-protocol spec §8.7): `basic`, a `username` and
`password`, answers a `Basic` challenge and is presented to a `Bearer` challenge's token service, which
is how most registries take them; `bearer` is a registry `token`, presented as it stands to a `Bearer`
challenge. A loader refuses a kind it cannot present, and a credential on a source that is not a
registry, before fetching anything. The credential is a secret as design 2.7 §7.3 defines one: the
engine never repeats it, in an error, an event, a summary or a log, where an `auth` member shows its
`kind` alone. `janus component push` and `pull`, which have no configuration and are not runs, read
`JANUS_OCI_USERNAME` and `JANUS_OCI_PASSWORD` instead, and the declaration they print names those two
variables as its `auth`. The cache lives at
`JANUS_COMPONENT_CACHE`, else the user cache directory's `pact-janus/components`, laid out as an OCI image
layout's `blobs/sha256/<hex>`. A load failure the loader produced carries `source: "engine"` and one of
`digest-mismatch`, `not-a-component`, `artifact-mismatch`, `signature-missing`, `signature-untrusted`,
`not-found`, `unauthorized` or `unavailable` as its code, inside the `component-unavailable` of §11.3.

The engine records each declared component a consumer session or verification run loaded: its name
and version, as its handshake gave them, and where its bytes came from, by the digest a declaration
would pin — an `oci` source's resolved manifest digest, a tag's included, or the SHA-256 of a `file`
source's bytes
([ADR 0097](../../decisions/0097-record-each-declared-component-a-session-or-run-loaded-by-the-digest-a-declaration-would-pin.md)).
A contract lists them as `metadata.components` (contract-file spec §3.2) and a verification summary as
`components` (engine-protocol spec §9.6). A loader says where it found the bytes, and a loader that
cannot is recorded by its source's kind alone.

A declaration may name the signer an `oci` source's artifact must be signed by
([ADR 0099](../../decisions/0099-verify-a-components-sigstore-signature-found-as-an-oci-referrer-against-the-signer-its-declaration-names.md)).
It sits on top of the digest, never instead of it. The digest says which bytes, and the signature says
who published them:

```json component-config
{ "components": [
    { "name": "csv",
      "source": { "kind": "oci", "reference": "ghcr.io/acme/janus-csv:1.2.0", "digest": "sha256:9f2c…",
                  "signature": { "identity": "https://github.com/acme/janus-csv/.github/workflows/release.yml@refs/tags/v1.2.0",
                                 "issuer": "https://token.actions.githubusercontent.com" } } } ] }
```

A signature is a Sigstore bundle attached to the artifact's manifest as an OCI referrer, as `cosign sign`
writes one. A loader lists the manifest's referrers through the referrers API, or, from a registry
without it, through the referrers tag schema's index (`sha256-<hex>`). It uses a referrer whose
`artifactType` begins `application/vnd.dev.sigstore.bundle` and whose `subject` is the manifest digest,
fetching it and its bundle by digest and checking both as it checks every blob. A bundle counts when it
is a DSSE envelope over an in-toto statement whose subject is the manifest digest and whose predicate is
`https://sigstore.dev/cosign/sign/v1` or `https://slsa.dev/provenance/v1`, and when it verifies in full
against the trusted root: certificate chain, SCT, transparency log entry and envelope signature. Its
certificate's identity must then match the declaration's. `issuer` is required, with exactly one of
`identity`, compared exactly, and `identity-pattern`, a regular expression that must match the whole
identity. A member of `signature` the loader does not know fails the load, because a trust constraint
that is ignored is not enforced.

The trusted root is the Sigstore public-good instance's, as the engine's release carries it, unless
`trusted-root` names a trusted root file. The host's loader resolves that path against the configuration
file, as it resolves a `file` source. Nothing is fetched from Sigstore at run time: a run reaches the
registry and nothing else. Verification happens after the digest is checked and before a byte is
compiled, both at load and in `janus component pull`. A pinned component whose signature verified once
loads again from the cache, its bundle verified again, with no request. A `file` source takes no
`signature`. A declaration with none loads unverified, as it always has.

A load with no signature from the trusted signer fails with `signature-missing` when nothing is
attached, and with `signature-untrusted` when something is but none of it verifies as from that signer,
naming who each one is from or why it does not verify. The engine records the signer it verified with
the component, as its source's `signer` (contract-file spec §3.2).

### 10.4 Grants

Grants are deny-by-default and per component:

| Grant | Meaning |
|---|---|
| `env` | environment variable names the component may read (never a wildcard in v1) |
| `fs` | directories preopened for it, each with `read` or `read-write`, each at the path it names, which the handshake's `grants` repeats |
| `network` | whether outbound sockets are granted at all |

An engine MUST NOT grant what a declaration does not list, MUST fail the load when a component's
imports exceed its grants (§9.2), and MUST report a denied capability as the component's own error
rather than as a matching failure. Grants are a property of the *project's* configuration, not of the
component's request: a component asking for more is information for the human reviewing the config.

## 11. Errors

### 11.1 `ComponentError`

Schema: [`schemas/v1/component-error.schema.json`](schemas/v1/component-error.schema.json). The shape
is the Engine Protocol's `EngineError` — `code`, `category`, `message`, `details` — with a
component-scoped code vocabulary, because the kernel passes it through verbatim (protocol §10.2) and a
second error shape at that boundary would only need translating.

| Category | v1 codes |
|---|---|
| `protocol` | `malformed-frame`, `handshake-required`, `operation-unsupported`, `protocol-version-unsupported` |
| `document` | `unsupported-content-type`, `decode-failed`, `encode-failed`, `unknown-operator`, `unknown-action`, `unknown-generator`, `invalid-config`, `generate-failed` |
| `component` | `transport-failed`, `hook-failed`, `capability-denied`, `unavailable` |
| `internal` | `internal` |

A `ComponentError` may carry `chain`, its layers outermost first, under protocol §10.1's rules: a
component that knows why it failed, in layers, says so there, and its `message` stays the whole
sentence ([ADR 0054](../../decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md)).

`details` conventions: `operation-unsupported` carries `op`; `unknown-operator`/`unknown-action`/
`unknown-generator` carry the name; `generate-failed` (a generator that cannot produce a value from what
it was given, such as a provider-state expression naming a value nobody provided) carries the generator; `decode-failed` carries `content-type` and, where it has one, a `path`; `capability-denied`
carries the grant it wanted.

### 11.2 When the component produces no error

A trap, a timeout, a crashed process or a panic in an in-tree component is still a failure that must
reach the caller as a value. The binding synthesises a `ComponentError` on the component's behalf, and
marks it: `source: "engine"`, with `code` one of `component-trapped`, `component-timeout`,
`component-exited`, or `component-malformed` for an answer that is not one (a frame that is not JSON, a
question asked twice, §6.6). The engine also answers embedded content too deep with an error of its
own, `embedding-too-deep` (§6.6), which reaches the component that asked, not the caller. The engine **MUST NOT translate** an error the component *did* produce — protocol
§10.2 is explicit that the kernel does not understand component error interiors — and MUST distinguish
the two cases, because "the component said no" and "the component died" send a reader to different
places.

### 11.3 At the engine boundary

Every component failure surfaces to the host as one of the protocol's two component codes:

| Situation | Engine error |
|---|---|
| a requirement no declared component satisfies, or no loader can load | `component-unavailable`, `details.component` naming the requirement, `details.loaders` naming what the embedding has |
| a namespaced operator or action with no component | `component-unavailable` (shape spec §3.7) |
| two declared components with the same name | `component-unavailable`, code `component-conflict` in `details` |
| a component that declared a contribution it may not (§2.4) | `component-unavailable`, `details.reason` = `component-invalid` |
| a component that answered with an error | `component-failed`, `details.error` = the `ComponentError` verbatim |
| a component that trapped, timed out or exited | `component-failed`, `details.error` = the synthesised error (§11.2) |
| a content component that refused a slot's octets (`decode`) | not an error: the slot fails at its path as a mismatch (§6.1) |

A `component-failed` error's `chain` is its own layer (`the '<component>' component failed`), then
the component error's `chain`, or the component error's `{code, message}` as one layer when it has
none. The engine copies the component's layers into place and reads nothing in them, so this is
not translating them: `details.error` still carries the component's error verbatim.

A component mismatch — a value the component's own matcher rejected — is **not** an error. It is a plan
result (§7.2) and travels as a mismatch, exactly as a kernel action's would.

## 12. Versioning and compatibility

### 12.1 Three versions, deliberately separate

| Version | Names | Changes when |
|---|---|---|
| the **component protocol** version | the frames and operations of this document | never, within v1; additively per protocol §11.2 |
| a **component's** version | one component's own releases | its author says so; majors are what contracts pin (§2.3) |
| the **plan grammar** version | the node grammar a plan document is written in | design 2.4 owns it |

Conflating any two of these is how a plugin ecosystem seizes up: an engine upgrade that forces every
component to re-release, or a component release that silently changes what a recorded contract means.

### 12.2 What a component may change

The engine protocol's additive-evolution rules (protocol §11.2) apply to these schemas unchanged, and
so does one rule from the shape language and plan grammar, restated here because it binds *component
authors* rather than this project:

- **A contributed operator's or action's semantics are frozen once published.** New behaviour is a new
  name. An operator's `admits` is recorded in contracts that will be read after everyone who wrote them
  has moved on (shape spec §9, plan grammar §7.1); redefining it silently changes what those contracts
  mean.
- **Contributions may be added**, and a component's declared list growing is not breaking.
- **A contribution may be deprecated but not removed** within a major version.

### 12.3 Components and the plan grammar

A component writes no plan, so no plan document crosses a version boundary from a component (ADR
0100). What a component names in a plan is its own actions, and what it names them for is shape
operators, whose names the shape language freezes (shape spec §9). Neither depends on the plan
grammar's version, so a component works on every engine that reads its component protocol, whatever
grammar the engine writes.

A plan document an engine reads back is still read under the grammar it declares and no other (plan grammar §7.1, [ADR 0022](../../decisions/0022-a-fragment-replaces-its-slots-plan-and-declares-a-grammar-the-engine-says-it-reads.md)
decision 2). Its actions in a component's namespace are that component's, and the core namespaces stay
reserved (§2.4), so a grammar that adds a core action never collides with a component's.

Until ADR 0100, a component could contribute a plan fragment, written against a grammar version the
engine listed in `component/hello` and refused as `grammar-skew` when it could not read it. Fragments
are withdrawn, and with them the list and that refusal.

## 13. Where full symmetry hurts

ADR 0012 committed the prototype to interface symmetry with two bindings, and the RFC asked for the
report, not just the decision. The report cannot be written yet — it needs 3.8, 4.2 and 8.1 — so what
this section fixes is **what must be measured and where each measurement lands**, so the Phase 9
write-up is an accumulation rather than an archaeology.

| Prediction | Evidence available now | Measured by |
|---|---|---|
| Per-body serialisation is the pipe binding's real cost, and content components pay it most | 2.6 ms per 100 KB round trip, double-ended serde (spike 1.4 §2) | 4.2 (JSON content through both bindings), 9.1 |
| Per-value dispatch is affordable at test scale; batching is the lever if it is not | 1.4 µs per plugin matcher call, ~700 K/s (spike 1.4 finding 3) | 4.2, 9.1 |
| Transports are the interface least suited to the WASM binding — they want sockets and long-lived servers | spike 1.5's HTTP transport was internally threaded; spike 1.2's engine wanted no sockets at all | 4.2, 8.3 |
| The primary embedding cannot host out-of-tree components at all | spike 1.2 (engine as guest) + spike 1.4 (hosting needs wasmtime) | ADR 0013; revisited in 9.2 |
| Keeping the in-tree JSON and HTTP components honest costs a maintained second binding | — | 9.4's conformance run; count the divergences it catches |
| "Documented by reading the core" is true only if a third party never needs engine source | — | 8.1, which is instructed to track every such moment |

The honest summary this design already supports: **interface symmetry is achievable day one and
packaging symmetry is not** — not for cost reasons, but because the embedding the project made primary
cannot host anything. A design that had committed to packaging symmetry would have discovered that in
Phase 4 with the HTTP transport half-written. Recording it here, with the loaders capability and the
conformance corpus as the two mechanisms that carry the consequences, is what task 2.6 owes the RFC's
question.
