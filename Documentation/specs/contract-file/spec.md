# Janus contract file specification (v1, final)

Plan task: **2.5**. Status: **final**.

A **Janus contract** is the record of what a consumer demonstrated against a mock, written so that a
provider can be held to exactly that and no more. It carries each interaction's shape once and the
concrete evidence of every variant that was exercised, and it is the only thing a verifier reads.

It is deliberately **not** a pact v5. [ADR
0011](../../decisions/0011-contracts-as-self-identifying-json-documents.md) settles why: the Pact
specification is governed by the Pact community, and naming this file "v5" would both claim a mandate
this project does not have and bind that specification's next version to a prototype's needs. It also
settles the format — a single self-identifying JSON object — the identification rules, canonical
writing, the placement rule and the broker posture. The evidence behind those choices, including every
rejected alternative, is the [contract file format
review](../../prototype/contract-file-format-review.md). This specification does not re-argue them; it says what
goes in the document.

The schemas under [`schemas/v1/`](schemas/v1/) are the **specified surface**, on the same terms as the
other Phase 2 designs': this prose defines their semantics, the schemas define their shapes, and they
follow the Engine Protocol's open-world authoring rules ([protocol spec
§2.2](../engine-protocol/spec.md#22-open-world-authoring-rules)).

## Contents

1. [Scope and conformance](#1-scope-and-conformance)
2. [The document](#2-the-document)
3. [The header](#3-the-header)
4. [Interactions](#4-interactions)
5. [Shapes and evidence](#5-shapes-and-evidence)
6. [Provider states](#6-provider-states)
7. [Component requirements](#7-component-requirements)
8. [Converting v1–v4 pacts](#8-converting-v1v4-pacts)
9. [Publishing to a broker](#9-publishing-to-a-broker)
10. [Versioning and stability](#10-versioning-and-stability)
11. [Errors](#11-errors)

Worked examples — the RFC's order interaction recorded end to end, and a v3 pact converted with its
findings — live under [`examples/`](examples/), validated by
`cargo test -p pact_janus_schema_compat`.

---

## 1. Scope and conformance

**MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** are to be interpreted as described in
RFC 2119.

Conformance roles:

- a **writer** produces contracts — in the prototype, the engine's consumer side at
  `consumer-session/finalise`;
- a **reader** consumes them — a verifier, the CLI, a subsumption checker, a broker-side tool;
- a **converter** turns a v1–v4 pact into a contract (`upgrade/pact`).

What this specification owns, and what it hands off:

| Concern | Owner |
|---|---|
| the document's identity, canonical writing and evolution | here |
| the interaction record: description, transport binding, states, parts, requirements | here |
| how shapes and exercised examples are written down | here |
| the encoding of variant-bound state parameters and their resolved values | here (semantics: design 2.3) |
| v1–v4 pact conversion rules and their findings | here |
| what a shape means, which operators exist, `admits` | design [2.2](../shape-language/spec.md) |
| which variants are selected, how they are named, the selection report's contents | design [2.3](../variant-semantics/spec.md) |
| plans — a contract contains none, and never should | design [2.4](../plan-grammar/spec.md) |
| transport and endpoint descriptors, component naming | design [2.6](../component-interfaces/spec.md) |
| the frames a contract travels in | design [2.1](../engine-protocol/spec.md) |

The **interaction specification** an author writes is this document's interaction record minus the
evidence: the same `description`, `transport`, `states`, `parts`, `requires` and `policy`, with no
`selection`.
Plan task 3.2 builds its parser; the schema names it `$defs/InteractionSpec` (added by plan task 6.1,
whose SDK bindings need the type an SDK actually builds). Keeping one document with one optional half
is what stops an author's input and the engine's output drifting into two schemas that describe the
same thing differently.

## 2. The document

### 2.1 What a contract is

A contract is one JSON object. Its interactions each carry a shape — the full space of values the
consumer said it would accept — and, beneath it, the concrete values of every variant that was
actually exercised. Shape without evidence is a claim; evidence without shape is a recording. A
contract is both, which is what lets design 2.8 ask whether a provider's declared shape is admitted by
the consumer's while a verifier separately replays what really happened.

**A contract contains no plan.** Plan grammar §7 is explicit and this specification agrees: a plan is a
rendering of how *this* engine executes a shape, and freezing one into a durable artifact would make
the artifact depend on a compiler version. The shape is the record.

### 2.2 A contract is only written when everything passed

A writer MUST NOT produce a contract unless every interaction verified successfully on every variant
design 2.3's sampling required it to exercise. This is the protocol's rule at
`consumer-session/finalise` (protocol spec §8.2) restated where the artifact is defined, because it is
the property the whole format depends on: everything in the file is demonstrated. A variant that was
required and never ran is `not-exercised`, and withholds the contract exactly as a failure does.

Only exercised variants are recorded, in any form other than the report's counts (variant semantics
§4.4). A contract cannot claim a variant that never ran.

### 2.3 Identity

`$format` carries the format token, `janus-contract/<major>`. A writer **MUST** emit it as the
document's first member, so a conformant file begins with the byte prefix `{"$format":`. JSON Schema
cannot express member order; this rule is the writer's, and a conformance test enforces it.

A reader identifies a contract in one of two modes:

- **strict** — compare the eleven-byte prefix. For pipelines that control their writers, and for
  rejecting non-contracts cheaply.
- **tolerant** — scan a bounded window (**8 KB**) for the member name `"$format"`. For files that have
  round-tripped through a broker, a formatter or a script.

Both modes degrade to a clear "this is not a Janus contract", never to a misparse. Identification
selects *which* schema to validate against; it never substitutes for validating. That split is the
point: today's pact tooling infers a format from the shape of the content it finds, and the
`contract-version-unsupported` cases that produces are the ones this rule exists to remove.

The choice of a `$`-prefixed name is not decoration. `$` is U+0024, below every digit and letter, so a
tool that re-serialises with sorted keys — the Pact Broker's own content-hashing path does exactly this
— moves `$format` to the *front*, not the back. A `$schema` URL MAY accompany it (`$format` still sorts
first, `f` before `s`); it is an identifier and a reader **MUST NOT** fetch it.

Outside the file: media type `application/vnd.pact.janus.contract.v1+json`, filename convention
`*.janus.json`. Both are hints layered above the prefix. Neither is ever the decision, because neither
survives a copy.

### 2.4 Canonical writing

A writer MUST produce: UTF-8 with no BOM; LF only; **compact** — no insignificant whitespace, so no
space after `:` or `,` and no newlines except the one trailing the document; a trailing newline; no
trailing whitespace. Members are emitted in the order this specification lists them, `$format` first.
Arrays are emitted in their specified order — `interactions` in identity order (§4.2), `variants` in
recorded order, which is run order (variant semantics §4.3, §5.1). Identity order is by `description`,
in code-point order, then by the canonical bytes of `states`, a missing `states` first
([ADR 0065](../../decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)).
Every writer sorts, so a contract merged from several sessions is the bytes one session recording all
of them would write, whichever was merged first.

The members this specification leaves open are emitted by what they are
([ADR 0037](../../decisions/0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md)).
A **record** another specification defines — the selection `report`, a variant's `assignment`, a
`variant-params` binding and its cases — is emitted with every object's members sorted by name, at every
depth. A **shape** node's own members are sorted by name, its `alternatives` too, and its child shapes
are written by the same rule; an `object` shape's `members` keep the order the author declared them in,
which is the order a mock serves them in (shape spec §4.3). A **document** is emitted as it was
submitted or produced: an `example`, an `any-of`'s `options`, a slot value's `content`, and a state's
parameter values, including a binding's `value` and `default`. A component operator's node is the
component's: its members are sorted by name, which a component reading them by name cannot tell
apart, and each member's value is emitted as submitted ([ADR 0082](../../decisions/0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md)). So the same content is the same bytes whichever SDK wrote it,
and an author's order is kept where it means something.

Scalars are written one way ([ADR 0063](../../decisions/0063-carry-a-contract-across-the-engine-boundary-as-its-text-and-pin-how-numbers-are-written.md)):

- **An integer** with no fraction or exponent that fits in a signed or unsigned 64-bit integer is
  written as its digits, with `-` when it is negative.
- **Any other number** is the nearest IEEE 754 double, written with the fewest significant digits
  that read back as that double. At least 1e-5 and below 1e16 in magnitude, it is positional, with
  `.0` when it has no fraction (`100.0`, `0.00001`, `1000000000000000.0`). Outside that range it is
  digits, an optional fraction, then `e`, a sign and an exponent (`1e+16`, `1.5e-7`, `5e-324`). Zero
  is `0.0`, negative zero `-0.0`, and `-0` is read as negative zero. An author's spelling is not kept
  (`1.10` is `1.1`, `1E2` is `100.0`), and nor is precision beyond a double outside 64-bit integers.
- **A string** escapes `"` and `\` with a backslash, writes `\b`, `\f`, `\n`, `\r` and `\t` for
  those controls and `\u00XX`, in lower-case hex, for any other below U+0020. Everything else is
  written as itself in UTF-8: `/`, U+007F, U+2028 and U+2029, and characters outside the basic plane.

`corpora/contracts/` holds a pact and the contract bytes `upgrade/pact` writes for it, for every
spelling above, and a test fails on any byte that moves. These are the engine's spellings: a host that
receives a contract as its text (engine-protocol spec §8.9) writes them as they are.

Compact, not pretty-printed: [ADR 0018](../../decisions/0018-canonical-contract-bytes-are-compact-not-pretty-printed.md)
found that a pretty form and §2.3's literal `{"$format":` byte prefix cannot both hold without a special
case for exactly one member, and that the special case buys nothing a machine reader needs — a
deserializer parses either form identically. `$format` first, with no whitespace inserted anywhere,
makes the byte prefix fall out of ordinary compact serialisation with no splice required. A human who
wants to read a contract reformats it with `jq`, an editor's format-on-save, or any JSON formatter;
that reformatting is lossless and is a display concern, never a second canonical form.

Determinism is not cosmetic. The same content written twice MUST produce the same bytes, because a
broker deduplicates on a content hash and a repository diffs on lines: a writer that reorders freely
turns every rebuild into a new contract version and every review into noise.

A reader MUST NOT assume its input is canonically formatted. This specification's own writer emits
compact bytes; a file that reached a reader by another path — round-tripped through a broker, a
formatter, git, or a hand edit — is exactly as valid, and parses the same, regardless of whitespace,
indentation or line breaks (§2.5's open-world rules already cover content; this is the same principle
applied to layout). `IdentifyMode::Tolerant` (§2.3) exists precisely for input whose formatting is no
longer this writer's own.

### 2.5 Reading

Readers follow the open-world rules (protocol spec §2.2): an unknown member is ignored, never rejected,
and SHOULD be preserved when re-encoding. This is not hypothetical here. A contract fetched back from a
Pact Broker has extra top-level members the broker merged in — its `_links` and timestamps — so a reader
that rejects what it does not recognise cannot read its own contracts back.

The one place the rule inverts is an unknown *shape operator*, which fails the interaction by name
(shape spec §3.7). Ignoring an unknown member loses nothing; ignoring an unknown constraint turns a
contract into a weaker contract that still reports success.

### 2.6 The exploded projection

A contract can also be written as a directory, for the one thing a single file does badly: reviewing a
large one.

```text
orders-ui--orders-api.janus/
  contract.json                    the contract with an empty "interactions"
  interactions/
    000-get-an-order.json          one interaction record per file
    001-cancel-an-order.json
```

**Packing** reads `contract.json`, then every `*.json` under `interactions/` in lexicographic filename
order, and uses them as the `interactions` array. **Unpacking** is the inverse. A filename is a
zero-padded index and a slug of the description, so lexicographic order is submission order and the
name says what the file holds; the index is authoritative and the slug is decoration.

The projection MUST be lossless and deterministic in both directions: packing an unpacked contract
reproduces the canonical bytes of §2.4, exactly. A round-trip test is the conformance requirement, and
it is the only one — an implementation that cannot round-trip has not implemented this.

**The directory is a rendering, never a second canonical form.** The engine returns a document, not a
directory: the contract crosses the boundary as the `contract` or `contract-text` member of
`consumer-session/finalise` and inline in `verification/verify` (protocol spec §8.2–8.3, §8.9), and the
kernel has no filesystem on the WASM path. Anything that reads a contract reads the packed form; the directory exists between a writer and a
code review and nowhere else.

Storing bodies as sidecar files — the other half of what a directory could buy — is **out of scope for
v1**. It needs a member that points out of the document and a naming scheme that survives packing, and
the size data behind [ADR 0011](../../decisions/0011-contracts-as-self-identifying-json-documents.md)
says nothing needs it yet: the tripwire that would justify it has a number, and until it fires this
would be a mechanism with no user.

## 3. The header

### 3.1 Consumer and provider

```json sketch
{ "consumer": { "name": "orders-ui" },
  "provider": { "name": "orders-api" } }
```

These member names and the path to `name` are fixed rather than chosen. Every broker deployed today
reads `consumer.name` and `provider.name` at exactly those paths and validates them against the names
in the publish request; keeping them costs two member names and buys correct storage, deduplication and
integration wiring on brokers that have never heard of Janus (§9). That is an affordance, not a
constraint on the design — nothing else in this specification is shaped by it.

### 3.2 Metadata, and the placement rule

**If it changes what a verifier does, it goes inside an interaction. If it only records how the file
came to exist, it goes in top-level `metadata`.**

That rule decides every placement question in this document, and it has a consequence worth stating
plainly: `metadata` is deliberately outside the contract's content-addressed identity. A broker that
hashes only the material affecting verification will not see a metadata change, so **an unchanged
consumer build produces no new contract version and triggers no provider verification**. Putting a
timestamp where it churned a version on every CI run would be a design error, not a convenience.

`metadata` names `writer` (a map of component name to version), `created` (RFC 3339), `build-url` and
`components`, and is open beyond them. A writer aiming for reproducible output — contracts committed to
a repository, say — SHOULD omit `created`, since a per-run timestamp defeats §2.4 for no reader's benefit.

`components` lists each declared component the writing session loaded (component-interfaces spec
§10.3, [ADR 0097](../../decisions/0097-record-each-declared-component-a-session-or-run-loaded-by-the-digest-a-declaration-would-pin.md)):
its `name` and `version`, as its handshake gave them, and its `source` — the declaration's `kind`, an
`oci` source's `reference` without its digest, and the `digest` a declaration would pin, which for a
`file` source is the SHA-256 of its bytes. When the declaration named the signer it trusts, `source`
also has the `signer` the loader verified, its `identity` and `issuer`
([ADR 0099](../../decisions/0099-verify-a-components-sigstore-signature-found-as-an-oci-referrer-against-the-signer-its-declaration-names.md)).
A `file` source's path is never written, since it differs
between machines, and nor is a credential. The embedding's own in-tree components are not listed, and
the member is absent when the session declared none. Entries are sorted by `name`, then `version`,
then the canonical bytes of `source`. A contract merged from several test files (§2.4) lists every
entry any of them wrote, once each, so two builds of one component may both appear.

```json sketch
{ "metadata": { "components": [
    { "name": "csv", "version": "1.2.0",
      "source": { "kind": "oci", "reference": "ghcr.io/acme/janus-csv:1.2.0", "digest": "sha256:9f2c…" } } ] } }
```

The engine does not write its own version. Every release would change every contract's bytes, which a
broker hashing the whole file would see as a new contract version, exactly the churn this section rules
out.

A contract **MUST NOT** carry `metadata.pactSpecification`. It would be untrue: a Janus contract
conforms to no pact specification version. Its absence is safe on today's brokers, which read it
defensively and fall through (§9).

## 4. Interactions

### 4.1 The record

```json sketch
{ "description": "get an order",
  "transport": { "kind": "http", "mode": "passive" },
  "states": [ { "name": "an order exists", "params": { "id": "42" } } ],
  "parts": { "request": { }, "response": { } },
  "content-types": { "response": { "body": "application/x-protobuf" } },
  "requires": [ { "component": "content/protobuf", "min-version": 2 } ],
  "policy": { "exclude": [ { "when": [ { "dimension": "response.body.status#value", "point": "SHIPPED" },
                                       { "dimension": "response.body.shippedAt#presence", "point": "absent" } ],
                             "reason": "the order service sets shippedAt when it ships" } ] },
  "selection": { "variants": [ ], "report": { } } }
```

`description`, `parts` and `selection` are required; a record without evidence is not an interaction
this format can carry (§2.2). `content-types` declares the media type of a content slot, and is §5.5's.

`policy` is the interaction's own sampling policy, design 2.3's third layer (variant semantics §3.8,
[ADR 0080](../../decisions/0080-write-an-exclusion-on-the-interaction-as-its-own-sampling-policy.md)): its exclusions and pins, and any other member the author set. It is
recorded as the author's specification gave it, with every `dimension` reference resolved to the
dimension's full id, and it is absent when the specification had none. What it did to the selection
is the selection report's (§5.2).

An interaction has **no `pending` member**, though a v4 pact's may ([ADR
0051](../../decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md)).
Whether a provider has yet to satisfy an interaction is a fact about two codebases at a moment, and a
contract version's identity is fixed (§2.3), so a flag written into it is never revised as the
provider catches up. A pending contract is the broker's to decide, from the provider's results, as it
decides a pending pact; a verifier honours it for a contract exactly as for a pact. Converting a
pending interaction is §8.4's `pending-dropped`, or `pending-excluded` when the conversion is asked
to leave it out.

### 4.2 Identity

An interaction is identified by its **`description` together with its `states`** — the pair today's
ecosystem already uses. A contract MUST NOT contain two interactions with the same description and the
same state list; a writer that would produce one fails with `contract-invalid` naming both.

A `description` is never empty. A v1–v4 pact's may be, and conversion gives it one (`description-made`,
§8.4).

Uniqueness is required rather than merely recommended because other designs address interactions by
name and cannot be ambiguous about which one they mean: variant semantics §6.7's `allow-state-unavailable`
waiver names an interaction and a variant, and design 5.5's `--interaction` filter selects one. A
duplicate description makes a waiver silently apply to two interactions, which is the kind of quiet
widening this project spends its exclusions machinery preventing.

It is also what merging joins on (engine-protocol spec §8.2, ADR 0065): two sessions recording one
consumer and provider into one file record an interaction once when they recorded it the same, byte for
byte, and conflict when they recorded it differently.

### 4.3 Transport

`transport` is an open descriptor. `kind` is an open string vocabulary (`http`, `https`, `message`);
`mode` distinguishes an interaction the consumer answers (`passive`) from one it emits (`emissive`,
protocol spec §8.2). Everything else in it — host, port, broker and topic details, options — belongs to
the transport component (design 2.6) and this schema does not describe it.

An unknown `kind` is `component-unavailable` naming it, never a silent skip. A verifier that cannot
speak an interaction's transport has not verified that interaction, and saying so is the only honest
outcome available.

A **message** is an `emissive` interaction ([ADR
0067](../../decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)).
Its `kind` is the transport it travels by, `message` when nothing more particular is known, and no
transport drives it in verification: its `produce-message` hooks produce the message and the plan
scores it (lifecycle-hooks spec §3.4), so a verifier needs no component for its `kind`. On the
consumer's side, a session with no transport of its kind started hands the message to the test
(engine-protocol spec §8.2).

## 5. Shapes and evidence

### 5.1 Parts, slots and shapes

An interaction describes **parts**; each part exposes named **slots**; each slot holds one shape
(shape spec §3.6). A contract records that structure directly:

```json sketch
{ "parts": {
    "response": {
      "status": { "shape": "equality", "example": 200 },
      "body":   { "shape": "object", "members": { } } } } }
```

Which parts exist and which slots they expose is the transport and content components' business, never
the kernel's. This specification fixes only the nesting — part name, then slot name, then a shape
document owned by design 2.2 — which is what keeps HTTP out of the kernel (architecture rule B3, plan
task 3.8). There is no `request`/`response` pair in the schema, because a message interaction has
neither and would need a second shape of interaction record if there were.

A message interaction's message is its **`message`** part, the part `produce-message` hooks produce:
`metadata`, an `object` shape over the message's metadata, and `body`, its contents, whose type is
declared in `content-types` as any body's is (§5.5). A synchronous message — a request the provider
answers with a message — also has a **`request`** part, the message the consumer sends, with the same
two slots. Nothing else marks it synchronous: the parts already say so (ADR 0067 decision 2).

```json sketch
{ "description": "an order was placed",
  "transport": { "kind": "message", "mode": "emissive" },
  "content-types": { "message": { "body": "application/json" } },
  "parts": { "message": {
      "metadata": { "shape": "object", "members": { "queue": { "shape": "equality", "example": "orders" } } },
      "body": { "shape": "object", "members": { "id": { "shape": "type", "example": 42 } } } } } }
```

### 5.2 The selection

`selection` **is design 2.3's variant-selection document** — `variants` plus `report` — with one
addition this design makes: each variant also carries the `parts` it produced. Nothing else about it is
restated here, and `contract.schema.json` deliberately constrains only the addition. Both hold, and the
worked examples are validated against both schemas to prove it.

That reuse is the point. The report is what makes a contract self-describing about its own coverage: a
reader sees that a 24-variant space was covered pairwise under `janus-ipog-v1` by six variants plus two
boundaries, rather than inferring it from the length of a list. Recording the selection *as 2.3's
document* means a contract cannot describe its coverage in terms the engine that computed it would not
recognise.

Each recorded variant carries `id`, `assignment`, its resolved `states` and its `parts`. The id is the
name and the assignment is the truth (variant semantics §2.2); both are recorded so that a variant from
an older contract stays interpretable against a shape that has since grown a dimension. A **label** is
never recorded.

### 5.3 Slot values

A recorded slot value is **always** a wrapper object:

```json sketch
{ "status": { "content": 200 },
  "body": { "content": { "id": "42", "status": "SHIPPED" },
            "encoded": "json",
            "content-type": "application/json" } }
```

`encoded` says how to read `content`: `json` (the default) is the value as it stands; `text` is a
string whose octets are its UTF-8 encoding; `base64` is RFC 4648 §4 octets, per [ADR
0006](../../decisions/0006-bytes-in-the-document-model-and-negotiated-frame-encoding.md).

The wrapper is unconditional, and that is a decision rather than an oversight. The compact alternative
— a bare value, wrapped only when it needs a tag — makes the wrapper *in-band*: a reader meeting an
object with `content` and `encoded` members cannot tell a tagged byte string from user data that
happens to have those members. That is precisely the trap ADR 0007 refused for shapes and variant
semantics §6.2 refused for state parameters, and the answer is the same one: the tag lives in its own
position, always. Uniformity costs a few characters in a machine-written file and removes an
ambiguity that would otherwise be undecidable.

Keeping `json` as the default is what preserves the property ADR 0006 protects: a JSON body is recorded
as JSON — readable in review, addressable by a matcher, diffable line by line — rather than as a base64
blob or an escaped string. Base64 is there for the payloads that need it, including the deliberately
malformed ones a contract test exists to catch.

An **absent** `content` member means the slot was empty. `"content": null` means the slot carried a
null. The distinction matters because shape spec §5.1 makes absence a value in the domain, and a
format that conflated the two would make `optional` unrecordable.

### 5.4 What the two halves are for

The shape and the evidence are read by different steps, and the contract carries exactly what each
needs:

| Half | Read by | Why |
|---|---|---|
| recorded **request** values, per variant | replay | the provider sees the bytes the consumer actually sent, not a re-derivation (variant semantics §5.2) |
| the **shape**, pinned to that variant | response matching | an `optional` pinned to `absent` admits only absence; matching against the whole shape would accept what the consumer never demonstrated |
| recorded **response** values, per variant | diffing, subsumption input, `explain` | evidence of what the consumer accepted, and the only record of it |
| the **assignment** | pinning | it is what "pinned to that variant" resolves against |

A verifier needs nothing else, and in particular re-samples nothing: it replays the recorded variants,
all of them, in recorded order (variant semantics §5.1).

### 5.5 Content types

A content slot's octets become a document through a content component (design 2.6 §6), and which
component that is depends on the slot's media type. A shape cannot say: it denotes a set of decoded
documents (ADR 0007), and two shapes admitting the same documents are the same shape however the
bytes were spelled. So the type is declared beside the parts, nested the same way
([ADR 0020](../../decisions/0020-a-content-slots-type-is-declared-on-the-interaction.md)):

```json sketch
{ "description": "orders as CSV",
  "content-types": { "response": { "body": "text/csv" } },
  "parts": { "response": {
      "status": { "shape": "equality", "example": 200 },
      "body": { "shape": "each-like", "items": { "shape": "object", "members": { } } } } } }
```

- **It is a decode instruction, not a constraint.** The declared type chooses the component that
  encodes the slot when the engine produces it (a mock's reply, a verifier's request) and the one that
  decodes it when it arrives; the shape applies to the document that comes out. A subsumption check
  does not compare declarations.
- **Every entry names a slot `parts` gives a shape.** One that does not is `interaction-invalid`,
  naming the entry: a declaration for a slot nobody wrote is a typo, and ignoring it would hide one.
- **An undeclared slot keeps the default.** A structured value is produced as `application/json`,
  anything else is passed as its plain value, and an arriving slot is decoded by the type it is
  labelled with. This is exactly what every contract written before this section meant.
- **The evidence repeats it.** A recorded variant's value for a declared slot carries the type in its
  `content-type` member (§5.3), with the document itself still recorded as JSON so it stays readable.
  A verifier encodes a replayed request slot through that component, and decodes the reply's
  declared slots under the declared type rather than the type the provider labelled them with — the
  consumer's shape is about the document as the consumer declared it. A reply labelled otherwise is not a mismatch,
  but a verification says so, as a `content-type-differs` warning before the result
  ([ADR 0101](../../decisions/0101-a-slot-that-cannot-be-decoded-fails-at-the-slot-a-decodes-losses-are-warnings-and-encode-is-given-the-shape.md)).
- **A converted contract's evidence is the pact's octets.** `janus upgrade` records a declared body as
  the pact recorded it, `text` when it is UTF-8 and `base64` otherwise, with the pact's type, so a
  replay sends the bytes the pact's verification sends; and it declares a multipart type without its
  boundary, which a reply names for itself (§8.2).
- **A boundary is the arrival's own.** A multipart slot labelled with a boundary is split at it, whatever
  boundary its declared type names, since a boundary frames the octets it labels and says nothing of the
  document; an unlabelled one is split at the declared boundary. A consumer that relies on one boundary
  pins it where it is a value, on a message's `contentType` or a `Content-Type` header
  ([ADR 0133](../../decisions/0133-split-a-multipart-arrival-at-the-boundary-it-is-labelled-with.md)).
- **A declared type needs a component.** An interaction declaring `text/csv` cannot be matched by an
  engine with no `text/csv` content component, and SHOULD say so in `requires` (§7) so the union check
  fails the run before it starts rather than at the first body.

### 5.6 Redacted members

A contract is published to a broker many people read, so it never holds a credential the test
happened to send ([ADR 0074](../../decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)).
Which members carry credentials is the transport's to say (component-interfaces spec §5.8): the
built-in HTTP transport names the request's `authorization`, `proxy-authorization` and `cookie`
headers and the response's `set-cookie`. A consumer session adds members and keeps some
(engine-protocol spec §8.2), and `janus upgrade` redacts the transport's (§8.4's `value-redacted`).

```json sketch
{ "description": "get an order",
  "parts": { "request": { "headers": { "shape": "object", "members": {
      "authorization": { "shape": "type", "example": ["[redacted]"] } } } } },
  "redacted": ["request.headers.authorization"] }
```

- **A member is named by a path**: a part, a slot, then member names, spelled as a plan path is without
  its `$.`, with a name quoted `['a.b']` when it needs to be. Names are compared ignoring ASCII case. A
  member step that meets an array applies to each element.
- **Under a redacted member, nothing the test sent is recorded.** Every recorded value and every
  shape's `example` is replaced, keeping its kind and structure: a string becomes `"[redacted]"`, a
  number `0`, a boolean `false`; objects and arrays keep their member names and lengths. An `equality`
  becomes a `type`. Patterns, bounds and generators are kept. A path into a slot recorded as octets
  replaces the slot's whole value.
- **An example there need not be admitted by its node** (shape spec §3.3), since nothing produces from
  it: a verifier replays the recorded value, and matches a response by the node's constraint.
- **`redacted` lists the paths the writer redacted**, sorted. It is absent when there were none, so an
  interaction with no credential is written exactly as it was before this section existed.
- **A verifier replays the placeholder** unless a `before-request` hook or the transport replaces it,
  and a failed result names the redacted members no hook replaced (engine-protocol spec §8.3). A
  provider that checks credentials in its tests supplies its own, as it does today with a request
  filter.

### 5.7 Content schemas

Some content cannot be read from its octets alone: a protobuf message's field names are in the
descriptors compiled from a `.proto`, not on the wire. §5.5 says a verifier reads a reply as the consumer
declared it, and the schema a slot was read with is part of that declaration. So a contract records it
([ADR 0123](../../decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)).
A content component answers `compile` with the schemas it read a slot with (component-interfaces spec
§6.3.1). The interaction names them in **`content-schemas`**, and the contract stores each once in its
top-level **`content-schemas`**:

```json sketch
{ "interactions": [
    { "description": "init plugin message",
      "content-types": { "message": { "body": "application/protobuf;message=.io.pact.plugin.InitPluginRequest" } },
      "content-schemas": [ "sha256:9b2e…" ] } ],
  "content-schemas": { "sha256:9b2e…": { "content": "CuIBChxnb29nbGUv…", "encoded": "base64" } } }
```

- **A key is its value's digest**: `sha256:` and the lower-case hexadecimal SHA-256 of the octets. A value
  is the octets as base64, with no `content-type`. An interaction lists its digests sorted, so a change of
  schema changes the interaction, as §3.2 requires.
- **A digest with no value, or a value that does not match its digest, is `contract-invalid`**, with a
  problem at the digest.
- **Every content request for one of the interaction's slots is given its schemas**, in a mock and in a
  verifier, so the provider's octets are read with what the consumer compiled, and a verifier needs
  none of the consumer's files.
- **Merging** (§2.4) keeps both contracts' entries. An entry no interaction names is not written, and both
  members are absent when there are none, so a contract with no such content is written exactly as it
  was before this section existed.

## 6. Provider states

A state carries its literal parameters in `params` and its variant-bound parameters in a sibling
`variant-params` member, whose contents are design 2.3's binding document:

```json sketch
{ "states": [
    { "name": "an order exists",
      "params": { "id": "42" },
      "variant-params": [
        { "name": "shipped",
          "dimension": "response.body.shippedAt#presence",
          "cases": [ { "point": "present", "value": true },
                     { "point": "absent",  "value": false } ] } ] } ] }
```

**Bindings appear once, on the interaction; resolved values appear per variant.** A recorded variant's
`states` carry `name` and `params` only, with every binding already resolved (variant semantics §6.4).
Recording both halves in both places would create two answers to the same question and a way for them
to disagree.

Two rules this design ratifies rather than invents:

- a `dimension` is recorded as the **resolved dimension id** — `response.body.shippedAt#presence`, never
  the author's `shippedAt` — so a verifier resolves nothing and cannot resolve it differently (variant
  semantics §6.3);
- a parameter name MUST NOT appear in both `params` and `variant-params` (variant semantics §6.2).

A parameter with no matching case and no default is **absent** from the resolved `params` — not null,
not empty — so a state handler that treats a missing parameter as a default keeps working.

## 7. Component requirements

An interaction names the components it cannot be matched without:

```json sketch
{ "requires": [ { "component": "content/protobuf", "min-version": 2 } ] }
```

`component` is `<interface>/<name>`; `min-version` is a **major** version and nothing finer. Majors
only, because ADR 0002 made the protocol coarse-grained on purpose and a contract that pins a patch
version is a contract that breaks on a bug fix it wanted.

Requirements live on the interaction, not on the contract, under §3.2's placement rule: they change
what a verifier can do. A verifier collects the union across interactions before it starts, and an
unsatisfiable requirement is `component-unavailable` naming the component — a named failure, never a
degraded run. The plan's `content/protobuf >= 2` is written structurally rather than as that string
because a document that has to be *evaluated* to be understood cannot be reviewed, which is the same
reasoning that keeps an expression language out of exclusions (variant semantics §3.5).

### 7.1 Pact plugins

An interaction that one of today's pact-plugins configured is recorded through the plugin's bridge,
`janus-plugin-bridge` (component-interfaces spec §9.3.1,
[ADR 0115](../../decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)):

- **A body the plugin compares** is the component operator `pact-plugin-<name>:compare-contents`. Its
  members are the action's argument, and its example is the body's octets. `allow-unexpected-keys` is
  `false` for a request and `true` for anything else.
- **A field-level rule** is `pact-plugin-<name>:match-field` on the value. Its members are the rule's
  argument, with the recorded value as `expected`.
- **A field-level generator** is the generator `pact-plugin-<name>:generate-field` on the value, its
  `config` the pact's own form: `{ "generator": { "type", "values" }, "path" }`
  ([ADR 0120](../../decisions/0120-a-plugins-generators-are-generators-its-bridge-contributes-on-the-shape-they-fill.md)).
- **A body the plugin generates** has the generator `pact-plugin-<name>:generate-content` on its
  `compare-contents` node. Its `config` is the body's `content-type`, its `generators` in the pact's form,
  keyed by the pact's paths, and `plugin-configuration`, written as the operator's is (below). It fills the
  body's octets whole (component-interfaces spec §7.3).
- **An exchange over the plugin's transport** has the bridge's kind (`grpc`) as its `transport.kind`.
  Each variant's `request` part holds `pact`, a v4 pact with this interaction alone, and `key`, the
  interaction's key there. The `response` part's `verdict` has the shape `pact-plugin-<name>:verdict`.
  The request has no shape, because it is replayed and never matched. A verifier adds `provider-state`
  when it sends it, and the slot is never recorded.

The interaction lists each bridge in `requires` (`matcher/pact-plugin-<name>`), and each plugin in
**`plugins`**, sorted by name, at the version a verifier loads. `min-version` cannot give that version.
A plugin's pact configuration, which a pact keeps once in its metadata, is stored once in the
contract's top-level **`plugin-configurations`**:

```json sketch
{ "interactions": [
    { "description": "a MATT request",
      "parts": { "response": { "body": {
        "shape": "pact-plugin-matt:compare-contents",
        "content-type": "application/matt",
        "expected": { "content": "TUFUVHdvcmxkTUFUVA==", "encoded": "base64" },
        "rules": {}, "allow-unexpected-keys": true,
        "plugin-configuration": { "interaction": {} },
        "example": "TUFUVHdvcmxkTUFUVA==", "encoded": "base64" } } },
      "requires": [ { "component": "matcher/pact-plugin-matt" } ],
      "plugins": [ { "name": "matt", "version": "0.1.1", "configuration": "sha256:4f1c…" } ] } ],
  "plugin-configurations": { "sha256:4f1c…": { "version": 1 } } }
```

- **A key is its value's digest:** `sha256:` and the lower-case hexadecimal SHA-256 of the value's JSON,
  written compactly with every object's members in name order. An interaction names the digest, so a
  change of configuration changes the interaction, as §3.2 requires.
- **A writer leaves the configuration out of the interaction, and a reader puts it back:** as the
  operator's `plugin-configuration.pact`, a content generator's `config.plugin-configuration.pact`, and
  as the plugin's `configuration` in the metadata of a recorded `pact`. A plugin with none is handed an empty object. A digest with no value, or a value
  that does not match its digest, is `contract-invalid`, with a problem at the `configuration` that
  names it.
- **Merging** (§2.4) keeps both contracts' entries. An entry no interaction names is not written.
- **Credentials** (§5.6) are redacted inside a recorded `pact` as they are in the request the plugin
  prepares, and listed by the same path (`request.metadata.authorization`). A redacted credential is
  also replaced wherever else the pact repeats it. A redacted `match-field`'s `expected` is replaced
  with its example.

A verifier told how to start the bridge declares one for each plugin a contract names, as it does for a
pact (engine-protocol spec §8.3). Without the bridge, the requirement is `component-unavailable`.

## 8. Converting v1–v4 pacts

### 8.1 What conversion is for

A provider must be able to adopt Janus without waiting for its consumers. Conversion is what makes that
true: an existing pact becomes a contract, verifies through the same plan path as a native one, and the
consumer changes nothing. `upgrade/pact` is document-in, document-out and session-less (protocol spec
§8.4). To convert an interaction that needs a pact plugin, it loads the plugin's bridge, because only
the bridge's handshake says what is the plugin's (§7.1).

Conversion is **not** required to be lossless, and pretending otherwise would be the failure mode here.
It is required to be *honest*: every place the conversion lost something or chose between readings
produces a finding (§8.4), and `janus upgrade` shows them.

### 8.2 Matching rules become shapes

A v1/v2 pact keys its rules by path; a v3/v4 pact keys them by category and path. Both resolve to "this
slot, this position, this constraint", which is where a shape node goes.

| v1–v4 matcher | shape | notes |
|---|---|---|
| *(no rule at a position)* | `equality` on the example | what v1–v4 already mean by an example with no rule; the conversion writes it down rather than changing it |
| `equality` | `equality` | on a list, the whole of it, its length and order, whatever is declared beside it ([ADR 0135](../../decisions/0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md)) |
| `type` | `type` | |
| `regex` | `regex` | the pattern is written anchored, `^(?:…)$`: a pact's pattern matches the whole value, as today's verifiers match it, and a shape's matches anywhere (shape spec §4.2), so the anchors are what keep the converted pact's verdicts (staged plan S1.18). Always wrapped, never only when the pattern looks unanchored: `^a\|b$` starts with `^` and ends with `$`, yet `b$` alone matches `xb` |
| `include` | `include` | v1–v4 apply it, `regex`, `date`, `time` and `timestamp` to a JSON value's text, whatever its kind; the shape reads text (and `regex` a number or a boolean), so what the rule admitted besides is `rule-narrowed` ([ADR 0144](../../decisions/0144-apply-a-v1-v4-rule-about-text-to-a-json-values-text.md)) |
| `number`, `integer`, `decimal` | `number`, `integer`, `decimal` | |
| `boolean`, `null` | `boolean`, `null` | |
| `date`, `time`, `timestamp` | `date`, `time`, `datetime` | format strings carry across character for character — the shape language's pattern vocabulary is the Java `DateTimeFormatter` subset v3/v4 already use (shape spec §4.2) |
| `semver` | `semver` | |
| `notEmpty` | `not-empty` | |
| `contentType` | `content-type` | v1–v4 detect the type of the octets; the shape reads the declared or labelled type, and asks the content components where that is none or `application/octet-stream`, so each is `rule-narrowed` ([ADR 0145](../../decisions/0145-detect-a-v1-v4-content-type-from-the-octets-alone.md), [ADR 0146](../../decisions/0146-detect-a-contracts-content-type-beyond-json-and-read-octet-stream-as-no-type.md)) |
| `min`, `max`, `minmax` on an array | `each-like` with `min`/`max` | the bound is the declaring array's own: a rule that only *cascades* to a nested array gives it `each-like` with `min: 0` and no `max`, because v1–v4 never re-apply a bound below the array that declared it. A bare `type` on an array names no bound, so v1–v4 admit any length, `[]` included: it becomes `each-like` with `min: 0`, with no finding ([ADR 0079](../../decisions/0079-keep-each-likes-minimum-at-one-and-exercise-a-list-that-may-be-empty-with-an-element-first.md)) |
| any rule on an array whose elements are not compared alike | `array` | v1–v4 compare each element with the pact's at its index, and one past the pact's last with its first, which `each-like`'s one shape cannot say. Elements that differ in kind, in their members or in the rules for their index become an entry each, at the pact's own length or the nearest the size rules allow: `rule-narrowed`, unless they allow no other. Elements that differ only in what their rules do not read, two texts under a `type` rule say, are alike. An empty array is checked against no rule, a size included, so it becomes an `each-like` of `any` with `min: 0` ([ADR 0135](../../decisions/0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md)) |
| `values` | `each-entry` over values | a rule below the map for one key's value cannot be said by one shape for every value: the values are converted at the pact's first member's key, so a rule for that key holds every value (`rule-narrowed`), and a rule for another key is dropped (`rule-unmapped`) ([ADR 0107](../../decisions/0107-apply-the-rules-below-an-eachvalue-matcher-as-the-verifier-pinned-at-1-5-0-does.md)) |
| `eachKey`, `eachValue` | `each-entry` over keys / values | `eachKey` by the rule's own matchers, `eachValue` by its own merged into the rules below the collection's values, as v1–v4 apply them, a rule for one key's value as for `values` ([ADR 0107](../../decisions/0107-apply-the-rules-below-an-eachvalue-matcher-as-the-verifier-pinned-at-1-5-0-does.md)). Every rule on one map is converted, in whatever order they are written: both together become one `each-entry`, with nothing lost, `min`, `max` and `notEmpty` beside them its bounds, and a rule it has no place for reported (`rule-unmapped`). `eachKey` with no rule for the values leaves them open, since v1–v4 then compare a member the pact names only when the reply has it (`rule-unmapped`). `eachValue` on a list is `each-like` (ADR 0048), with the bounds of the `min`, `max` and `notEmpty` rules beside it, else `min: 0`. The elements are held to the `eachValue` rule alone, so what the other rules ask of them is reported when it adds something, as is a rule `each-like` has no place for (`rule-unmapped`); of an `OR`, the first rule survives (`rule-combination-or`) |
| `arrayContains` | `contains` | a rule beside it is reported (`rule-unmapped`) |
| `statusCode` | `http:status-class` | a component operator, not a core one — the kernel does not know what a status class is (shape spec §3.5). Its members are `class` (`information`, `success`, `redirect`, `client-error`, `server-error`, `non-error`, `error`) or `codes`, a list of statuses; the built-in HTTP component runs it ([ADR 0057](../../decisions/0057-the-http-component-runs-http-status-class-as-an-in-tree-matcher.md)) |
| a rule `pact_models` reads as a plugin's, in a pact that names no plugin, such as pact-jvm's `ignore-order` | `pact:<rule>`, its configuration as members and the position's value as its example | a component operator nothing provides, written with no requirement, so it fails its interaction by name as today's verifier fails the rule, and the rest of the contract verifies. Nothing below it is walked. As one alternative of an `OR` beside others it never matches, and is left out. `rule-unmapped` ([ADR 0073](../../decisions/0073-name-a-rule-nobody-implements-as-the-pact-components-operator-and-fail-by-it.md)) |
| a `Content-Type` header, or a message's `contentType`, with no rule, or an `Accept` header of one media type | `http:media-type` | a component operator, as `http:status-class` is: v1–v4 compare it as a media type, the same type and subtype and the pact's parameters, others allowed, and the shape language's own operators cannot say so. Its member `type` and its example are the pact's value; the interaction requires the built-in HTTP component, which runs it, and the finding is a `rule-narrowed` note ([ADR 0071](../../decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md); `Accept`, [ADR 0083](../../decisions/0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md)) |
| another header with no rule, which `pact_models` read as several values or whose value has a comma | `http:list` | a component operator: v1–v4 compare such a header as a list, ignoring whitespace around its commas and how its field lines frame it. Its member `elements` is the pact's values joined with commas and split at each comma outside a quoted string, and its example is those values joined with `", "`; the interaction requires the built-in HTTP component, and the finding is a `rule-narrowed` note ([ADR 0082](../../decisions/0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md)). Any other header with no rule is `equality` on each value, a parameter (`;`) compared as text, as v1–v4 compare it. An `Accept` of several elements is a `rule-narrowed` judgement, since v1–v4 compare each as a media type, its parameters as a set, and `http:list` compares each exactly ([ADR 0083](../../decisions/0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md)) |
| a rule on a header | `each-like` of the rule's shape, `min: 1` | today's verifier applies a header's rule to each of its values, so the header must be sent, as often as the reply likes. The item's example is the pact's first value, which is what a mock serves (ADR 0082). A rule on one value of the header, by index, keeps each value as its own entry |

**Bodies** are converted by their type, as the legacy compiler compares them ([ADR
0047](../../decisions/0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)).
JSON is walked as the table says, and declares its type in `content-types` (§5.5) with no requirement,
since every engine reads JSON (ADR 0048). A text body that is UTF-8, a form, XML and multipart declare
their type and require the built-in component that reads it. Their shapes are over
that component's document: text as one value at `$`, a form as each name's values, XML element by
element, its text as `#trimmed` so whitespace around it counts no more than it did
([ADR 0075](../../decisions/0075-keep-xml-text-as-written-beside-the-text-todays-verifier-reads.md)),
multipart part by part. A binary body, or text that is not UTF-8, is bytes with a base64
example, left undeclared. A YAML body, which v1–v4 compare as text or octets and never as the document it
holds, declares `text/plain` and is one value at `$`, and a YAML part, which nothing can have read as text,
is `any` (`body-not-parsed`)
([ADR 0136](../../decisions/0136-read-yaml-bodies-through-a-built-in-yaml-component-by-the-core-schema.md)).
A number or boolean rule on text (an attribute, a form, query or header value,
a path) becomes the pattern v1–v4 read the text by (`rule-as-pattern`). When the pact names no
`Content-Type` header, its check that the reply's type agrees with its body's becomes a
pattern on the reply's `content-type` header (`body-type-on-header`), `optional` when the pact's own body
would be detected as its type with no label, and required when it would not. A `type` rule on a whole text or
binary body becomes `not-empty`, since v1–v4 fail an empty body before they apply a rule to it
([ADR 0137](../../decisions/0137-hold-an-unlabelled-reply-to-its-detected-type-and-a-ruled-body-to-having-content.md)).

Two constructs need judgement rather than a row:

- **Several rules at one path combined with `AND`.** Where one rule subsumes the other, the narrower
  survives and the conversion reports a `note`. Where neither does, the shape language has no
  intersection operator: the converter keeps the first rule and reports `rule-unmapped` as `lossy`.
- **`combine: "OR"`.** A disjunction of constraints denotes the union of what each admits. The shape
  language expresses that only where the alternatives are value sets it can name; where it cannot, the
  converter keeps the first rule and reports `rule-combination-or` as `lossy`.

**Messages** are converted part by part ([ADR
0067](../../decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)).
A v3 message and a v4 asynchronous message become an emissive interaction with a `message` part, and a
v4 synchronous message one with a `request` part from its request and a `message` part from its first
response; a second response is `responses-dropped`. The `kind` is the transport the pact names, else
`message`. The metadata is an `object` with a member per key, by the key's rule, else `equality`; a
`contentType` with no rule is `http:media-type`, as a header's is (below). The contents are converted as a body of their type is, above. Today's check that the
produced message's type agrees with the pact's is on the metadata's `contentType`: the pact's own when
it names one, else an `optional` pattern that admits what the check admits (`body-type-on-metadata`). The
pattern also admits an empty type for a v3 message or a synchronous one's response, which v1–v4 hold to its
contents alone. They compare a v4 asynchronous message's type with the one its metadata states too, by any
metadata rule for it, which the contract does not (`rule-unmapped`)
([ADR 0138](../../decisions/0138-hold-a-message-to-its-contents-type-as-metadata-when-it-states-one.md)).
A verifier reads a produced message's `contentType` as today's verifier reads its type: the body's
label, else the metadata's own, else what its octets are detected as (lifecycle-hooks spec §3.4).

**Generators** map onto the shape's `generator` member (shape spec §3.4) at the position today's
verifier generates into, naming the built-in `pact` component's generator and its configuration: `{
"name": "pact:RandomInt", "config": { "min": 1, "max": 100 } }` ([ADR 0048](../../decisions/0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md)). A verifier fills a
request's when it sends it, and a mock a response's when it serves it. A plugin's generator names its
bridge's (§7.1), and an interaction that needs the plugin only for a generator names it in `plugins` and
`requires` as one with a plugin rule does. A generator no component provides (`MockServerURL`, a plugin's
that no loaded bridge contributes), one today's verifier does not apply (in a text, binary or multipart
body), or one whose path names no position of the converted shape produces `generator-dropped`. A dropped
generator is lossy but not dangerous — it weakens what the contract can *produce*, never what it
*accepts*.

### 8.3 The single example becomes the sole variant

A converted interaction has one variant. Its shape has no variant dimensions, so the space is `size: 1`
with `dimensions: 0`, the base variant is the only variant, and every strategy agrees on it. The
recorded variant is `id: "base"` with an empty `assignment`, and its `parts` are the pact's request and
response examples, or a message's own.

There is no special case anywhere for this. Variant semantics §9 makes the same point from the other
side: the degenerate contract falls out of the arithmetic rather than branching around it, which is the
test of whether the arithmetic was right.

**Where converted rules do contribute dimensions.** Not every conversion is that clean. A `min` on an
array becomes an `each-like` with a minimum, and that operator contributes a cardinality dimension
(shape spec §6), so the space is larger than one while the pact still demonstrates a single example.
The honesty rule (§2.2) settles what to do: exactly one variant is recorded, the selection is `base`
alone, `strategy` is `base-only`, and the report says `selected: 1` against a `space.size` above 1.

That refines variant semantics §9 rather than contradicting it. §9 describes the fully degenerate case
and says `size = 1`; the invariant that holds for *every* conversion is `selected = 1`. A converted
contract is honestly under-covered, its own report says by how much, and the way to fix it is to run
the consumer's suite under Janus — which is the incentive the migration path wants anyway.

### 8.4 Findings

Schema: [`schemas/v1/upgrade-findings.schema.json`](schemas/v1/upgrade-findings.schema.json). Each
finding carries a `code` from an open vocabulary, a `kind`, a JSON pointer into the **source pact** —
the file the author is looking at — prose addressed to that author, and optionally a `target` pointer
into the converted contract.

`kind` separates three things that would otherwise be read as one severity: `lossy` (the contract now
says less than the pact did), `judgement` (the converter chose between readings the pact did not
distinguish), and `note` (neither, and still worth reading).

| Code | Kind | Raised when |
|---|---|---|
| `example-frozen-as-equality` | `note` | a position had no rule, so its example became an `equality` constraint |
| `rule-unmapped` | `lossy` | no shape equivalent, including unresolvable `AND` combinations |
| `rule-combination-or` | `lossy` | `combine: "OR"` the shape language cannot name |
| `rule-narrowed` | `judgement` | a rule mapped onto a strictly narrower operator, or what v1–v4 compare loosely became exact: an `Accept` of several elements and no rule, a group of XML children or multipart parts the reply may have more of (ADR 0047), a rule about text that also admits a value that is not text (ADR 0144), or a `contentType` rule (ADR 0145), twice when the pact labels the content another type, since no reply then passes the contract (ADR 0146). A `note` when a rule, or a header with none, became a component's operator, which the interaction now requires (ADR 0057, ADR 0071, ADR 0082, ADR 0083) |
| `generator-dropped` | `lossy` | a generator no component provides (a plugin's no loaded bridge contributes), one today's verifier does not apply, or one whose path names no position of the converted shape |
| `request-body-opened` | `lossy` | a request body was an object, a form or XML: v1–v4 close it to unnamed members, names, attributes and children, shapes cannot (ADR 0007) |
| `response-body-opened` | `lossy` | a response form, or an XML element a type rule reaches the children of: v1–v4 close it to names or children the pact does not have, shapes cannot (ADR 0047) |
| `body-type-on-header` | `judgement` | the pact named no `Content-Type` header, and its check of the reply's type became a pattern on the header, which refuses a label that is not a type or has a wildcard (ADR 0047); the header is required when the pact's own body would not be detected as its type (ADR 0137) |
| `body-type-on-metadata` | `judgement` | a message's metadata named no `contentType`, and its check of the produced message's type became a pattern on the metadata's `contentType`, which refuses a label that is not a type or has a wildcard (ADR 0067); it is required when the pact's own contents would not be detected as their type (ADR 0137) |
| `empty-body-admitted` | `lossy` | a pattern on a whole text or binary body admits the empty text, and v1–v4 fail an empty body before they apply it (ADR 0137) |
| `rule-as-pattern` | `note` | a number or boolean rule on text became the pattern v1–v4 read the text by; an integer's admits values too large for 64 bits (ADR 0047) |
| `request-query-opened` | `lossy` | every request: v1–v4 close its query to unnamed parameters — one with no query admits none — and shapes cannot (ADR 0007) |
| `content-type-inferred` | `judgement` | the pact declared no content type and one was inferred from the body |
| `body-not-parsed` | `lossy` or `judgement` | a body is not what its content type says: `lossy` when it could not be read as its type and nothing is asserted about it, `judgement` when it is text that is not UTF-8 and is compared as octets |
| `state-params-untyped` | `note` | v3 state parameters carried across as-is; the format types them, the pact did not |
| `description-made` | `judgement` | the pact's interaction has no description, which a contract's must have (§4.2): it is described by what it is, its method and path (`GET /orders/1`), or `a message`, `a <transport> message` when it names a transport |
| `duplicate-description` | `lossy` | two interactions collided under §4.2 and were disambiguated |
| `pending-dropped` | `lossy` | a v4 interaction was marked pending, which a contract has no form for (§4.1): it is converted, and a failure of it fails the run (ADR 0051) |
| `pending-excluded` | `lossy` | the conversion was asked to leave pending interactions out (`upgrade/pact`'s `exclude-pending`), and this one was: the contract says nothing about it (ADR 0051) |
| `interaction-dropped` | `lossy` | an interaction could not be converted at all: one that needs a pact plugin with no bridge, or whose bridges cannot verify all of it, with the plugin and the reason in the message (§7.1, ADR 0115), or one that is neither HTTP nor a message |
| `responses-dropped` | `lossy` | a synchronous message expects more than one response, and the contract records the first; today's verifier fails it for expecting more (ADR 0067) |
| `value-redacted` | `note` | a member that carries a credential (§5.6) is recorded as a placeholder, which a verifier sends unless something replaces it; the pact is unchanged (ADR 0074) |

An empty `findings` list is a claim, and a strong one: the conversion was exact. No interaction with an
HTTP request can make it, because `request-query-opened` is raised for every one — the loss is real
on every request, and a list that left it out would make "empty" a claim nobody could trust.

## 9. Publishing to a broker

**Compatible by default, enhanced when available.** A contract is a self-contained JSON object, so
every Pact Broker in the field stores it, deduplicates it, diffs it, fires `contract_content_changed`
and feeds `can-i-deploy` — and the broker UI, which cannot render it as interactions, degrades to
readable pretty-printed JSON rather than failing.

A host publishing to a broker declares `specification: "pact"` and `contentType: "application/json"`,
because those are the values the publish endpoint accepts. That is the broker's word for the row it
stores, not a claim about the format, and it is what makes Janus usable against brokers nobody has
upgraded yet. First-class support — a `janus` specification value the broker understands end to end —
is worth contributing upstream and is scoped in the format review §8.4; it is a change to several
sites, not an allowlist edit, and self-hosted brokers pin versions for years. So the default posture
above is the design, not a transitional measure.

Three affordances make the default work, and they are the only places broker compatibility touches this
specification:

| Affordance | What it buys |
|---|---|
| `consumer.name`, `provider.name` at those paths | the publish request validates; pacticipants wire up correctly |
| the interaction array named `interactions` | the broker hashes the material that affects verification and nothing else, so §3.2's placement rule gets the deduplication semantics it wants for free |
| no `metadata.pactSpecification` | a defensive read falls through cleanly, and the file tells no untruth |

One operational note that is not a format concern but bites before any format limit does: brokers
behind a reverse proxy commonly cap request bodies well below the size a large contract can reach. The
answer is compression on the publish path, not a different file format. It needs a broker that reads
a compressed body, and today's Pact Broker does not, so a publisher compresses only when the broker
says it can (engine-protocol spec §8.7), and until brokers do, the proxy's cap is the deployment's to
raise.

## 10. Versioning and stability

**One version line.** `$format`'s major is the document's compatibility line, and the open-world
authoring rules govern everything additive within it. A new optional member, a new value in an open
vocabulary, a new part or slot name: all additive, no bump. Removing a member, renaming one, or
changing what an existing one means: a major bump, and the checker in
[`tools/schema-compat`](../../../tools/schema-compat/README.md) enforces the difference in CI.

**Embedded vocabularies carry no version members of their own**, because each already has a mechanism
suited to its own failure mode and a second one could only disagree with the first:

- **shapes version by operator name.** An engine meeting an operator it does not implement fails the
  interaction and names it (shape spec §3.7); an operator's meaning is never redefined (§9). That is
  per-operator granularity with a precise error, which a document-level shape version could only
  coarsen.
- **variants version by policy name.** `janus-ipog-v1` denotes one algorithm forever; a different
  algorithm gets a different name (variant semantics §7). A version number wearing a better name.
- **plans never appear** (§2.1).

**Recorded artifacts outlive the code that wrote them.** That is the reason for every rule in §2.3 and
§2.4, and the reason the format is text: a contract written today must be readable by a toolchain
nobody has written yet, with no negotiation and no shared library.

## 11. Errors

Codes are the protocol's (protocol spec §10, `engine-error.schema.json`). These two used to be
`pact-invalid`/`pact-version-unsupported`, predating the naming decision in ADR 0011; they are
renamed here to `contract-invalid`/`contract-version-unsupported` while the prototype is still in its
design phase and no engine implementation exists to dispatch on the old names (protocol spec §10.2) —
the "renaming breaks every reader" cost this note used to weigh against is zero today and grows once
Phase 3 starts, which is exactly why the fix belongs now rather than later.

| Condition | Code |
|---|---|
| not a Janus contract, or unreadable as one | `contract-invalid` |
| `$format` names a major this engine does not implement | `contract-version-unsupported` |
| structurally invalid — missing required member, duplicate interaction identity (§4.2), a name in both `params` and `variant-params` (§6) | `contract-invalid`, with `problems[]` positions |
| a shape operator the engine does not implement | `interaction-invalid`, naming the operator (shape spec §3.7) |
| a plugin configuration that is missing, or does not match its digest (§7.1) | `contract-invalid`, with a problem at the `configuration` that names it |
| a required component missing or too old (§7) | `component-unavailable`, `details.component` naming the requirement |
| a variant id that is not in the contract | `variant-not-found` |

`problems[]` entries carry an RFC 6901 pointer into the contract. A reader that cannot say *where* a
contract is wrong has not diagnosed it — these files are read by people, and an error that names a
position is the difference between a fix and a bisect.
