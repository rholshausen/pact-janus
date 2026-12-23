# Engine Protocol specification (v1, final)

Plan task: **2.1**. Status: **final**.

This document specifies the protocol between a Pact Janus SDK (or the CLI, or any other host)
and the Pact Janus engine: the session model, the operation set, event and stream semantics,
the structured error taxonomy, version and capability negotiation, and the compatibility policy.

The protocol's architecture is fixed by [ADR 0002](../../decisions/0002-document-first-protocol-over-frozen-pipes.md):
schema-governed JSON documents ("frames") carried over frozen, never-growing byte-pipes, one
pipe per embedding ([ADR 0023](../../decisions/0023-the-subprocess-is-the-primary-embedding-and-wasm-serves-offline-operations.md),
superseding ADR 0003). The
JSON Schemas under [`schemas/v1/`](schemas/v1/) are the **specified surface** — this prose
defines their semantics; the schemas define their shapes. When prose and schema disagree, that
is a bug in this specification; file it rather than inferring precedence. The schemas govern
each frame as a *document* (§2.4); UTF-8 JSON is how a frame is written unless the two parties
negotiated otherwise (§3.4), and v1 defines no other encoding.

Evidence and obligations feeding this design come from spikes
[1.1](../../../spikes/1.1-idl-bakeoff/FINDINGS.md) (evolution gauntlet, bindings round),
[1.3](../../../spikes/1.3-subprocess-embedding/FINDINGS.md) (subprocess lifecycle and framing)
and [1.5](../../../spikes/1.5-message-transport-shape/FINDINGS.md) (transport shape,
passive/emissive interactions).

## Contents

1. [Scope and conformance](#1-scope-and-conformance)
2. [The schema regime](#2-the-schema-regime)
3. [Byte-pipes and framing](#3-byte-pipes-and-framing)
4. [Frames: the protocol envelope](#4-frames-the-protocol-envelope)
5. [Handshake, version and capability negotiation](#5-handshake-version-and-capability-negotiation)
6. [Engine lifecycle: shutdown and liveness](#6-engine-lifecycle-shutdown-and-liveness)
7. [Sessions](#7-sessions)
8. [Operation set](#8-operation-set)
9. [Events and streams](#9-events-and-streams)
10. [Error taxonomy](#10-error-taxonomy)
11. [Compatibility policy](#11-compatibility-policy)

Worked frame-by-frame transcripts — a consumer HTTP session, a verification run with its
event stream, verifying from and publishing to a Pact Broker, and the failure paths — live under
[`examples/`](examples/); every frame in
them is validated against the schemas by `cargo test -p pact_janus_schema_compat`, so the
examples are executable and cannot drift from the schemas.

---

## 1. Scope and conformance

The key words **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** are to be
interpreted as described in RFC 2119.

Two conformance roles:

- **Engine**: the party that implements the operations — the Janus kernel behind any of the
  three pipes.
- **Host**: the party that invokes them — an SDK's embedding layer, the CLI driving a local
  engine, or a test harness.

The protocol is *coarse-grained and document-oriented*: a host submits complete documents (an
interaction specification, a verification request) and receives complete documents and events
back. Orchestration lives inside the engine. Two rules from the RFC are load-bearing and appear
throughout:

- **Errors are values.** Every operation returns either a result document or a structured
  error document (§10). Panics, exceptions and traps MUST NOT cross the pipe; an engine that
  cannot produce a result MUST produce an error frame instead.
- **Sessions are the only resource.** No operation creates a handle that requires its own
  cleanup call; everything a session allocates is released when the session ends (§7). There
  are no free/destroy/close operations other than session finalisation and engine `shutdown`.

Out of scope here: the component interfaces behind the engine (design [2.6](../component-interfaces/spec.md)), the interaction
specification and shape language carried *inside* frames (designs 2.2/2.4 — this spec treats
those documents as opaque objects with their own schemas), and the Janus contract format (2.5).

## 2. The schema regime

### 2.1 Schemas are the surface

Every frame and every operation body is governed by a JSON Schema (draft 2020-12) under
`schemas/`, versioned by directory (`schemas/v1/`, `schemas/v2/`, …). The directory version is
the **protocol version** negotiated in the handshake (§5). Within one protocol version, schemas
evolve **additively only** (§11); a change the compatibility checker (§11.4) classifies as
breaking requires a new protocol version directory, which is expected to be rare by design —
the open-world rules below exist so that vocabulary growth, the common case, is never breaking.

### 2.2 Open-world authoring rules

These rules are normative for every schema in this specification, and for every schema a
component or plugin contributes under its own namespace. They are the mechanism by which an old
party degrades *with the unknown named* instead of breaking or silently misreading (spike 1.1,
findings 10–12). The compatibility checker enforces them in CI.

1. **Open vocabularies are strings, never `enum`.** Any set expected to grow — operation
   names, event kinds, error codes, action names, capability names — is typed as a plain
   `string` with the advisory annotation **`x-known-values`** listing the values known at
   authoring time. The `enum` keyword is reserved for genuinely closed sets (none exist in v1).
2. **Unknown members are ignored, and preserved where practical.** A reader encountering an
   object member it does not know MUST ignore it (never fail) and SHOULD preserve it when
   re-encoding the document. Schemas MUST NOT set `additionalProperties: false`.
3. **Discriminators are open.** A reader encountering an unknown value in a discriminator
   position (frame `type`, event `kind`, error `code`) applies *policy* — skip, warn, surface —
   chosen with the unknown value in hand; it MUST NOT crash and MUST NOT silently coerce the
   value to a default.
4. **Envelopes are closed control-flow shapes.** The frame envelope (§4) and result/error
   pairing are small, project-owned structures whose *required* members are fixed here. New
   envelope members may be added additively (rule 2 covers old readers), but structural change
   to the envelope is a protocol-version bump. Typed structure lives only where it cannot
   break; everything that grows lives in open vocabularies and payload documents.
5. **Titles are short and type-shaped.** Schema `title`s name the type (`RequestFrame`,
   `EngineError`) because binding generators derive type names from them (spike 1.1,
   finding 15). Prose belongs in `description`.
6. **Schemas are self-contained.** No remote `$ref`; validators MUST embed the schemas and
   MUST NOT resolve references over the network (spike 1.1, finding 13).

### 2.3 Typed views

Language bindings are *generated from* the schemas (typify for Rust,
json-schema-to-typescript, jsonschema2pojo or equivalents) and are never hand-edited. One
exception, normative for the engine itself: the **Rust envelope types are project-owned** and
carry an explicit extra-fields map (`#[serde(flatten)]`), because generated Rust types drop
unknown members and would make the engine a lossy intermediary (spike 1.1, finding 14).

### 2.4 The document model: JSON values plus bytes

Frames are *documents*, and a document is a value in this model: `null`, boolean, number,
string, array, object — the JSON types — plus one logical type the JSON **syntax** cannot
carry, **bytes**: an arbitrary, possibly non-textual octet sequence.

Bytes are not a convenience. A JSON string is a sequence of Unicode code points, so an
arbitrary octet sequence has no representation as one, and contract testing is exactly the
domain that must carry such sequences intact: protobuf and other binary content types,
compressed or encrypted bodies, binary media, and — the case that decides it — payloads that
are *deliberately* malformed, because a contract test asserts on what the provider actually
sent, never on a repaired transcription of it. A protocol that can only carry well-formed
text cannot express the failures it exists to detect.

**The JSON projection.** A member carrying bytes is declared in the schema as

```json
{ "type": "string", "contentEncoding": "base64" }
```

and its JSON encoding is the octet sequence in base64 (RFC 4648 §4: standard alphabet, with
padding). Writers MUST encode; readers MUST decode and MUST NOT interpret the member as text.
The projection MUST be lossless in both directions — decode(encode(b)) == b for every octet
sequence b. `contentEncoding` is annotation-only in draft 2020-12, so validators do not
enforce any of this; the marker's meaning is normative *here*, and the compatibility checker
enforces its stability (§11.2).

**Text stays text.** A member whose value is genuinely a string remains a plain `string`, even
when it holds a body. Whether a member is text or bytes is a per-member choice fixed for the
life of the protocol version: changing it is breaking in both directions (§11.2).

That freeze is cheaper than it sounds, because **bytes is the wider type**: base64 carries the
octets of a text value perfectly well, so a member declared bytes that turns out to only ever
hold text costs a little width and nothing else, while a member declared text can never carry
the one stray non-UTF-8 payload that a contract test exists to catch. When a member's content
is not certainly text for all time, declare it bytes.

**Member order is carried, never compared** ([ADR 0037](../../decisions/0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md)).
An object's members have an order, the order they were written in, and an engine MUST keep it
from where a document enters to where it leaves: a decoded body, a shape's members, an example.
Two objects with the same members are nonetheless the same value in any order, and nothing an
engine decides may depend on the order. That is what lets a mock serve a CSV body's columns as
the consumer declared them, while a JSON provider that reorders its members still passes.

### 2.5 Tagged content: choosing the representation per call

The static declaration above fixes a member's type in the schema. Some members instead carry
*whichever* representation suits the value at hand, chosen per call and announced in the
document — the pattern the pact file format already uses for bodies, and the one most payload
members want. It exists because base64 is the wrong default for structured text: a JSON body
stored as base64 makes a pact file unreadable to the humans who read pact files constantly,
and forces a matcher to decode before it can address into a structure it would rather navigate
directly.

Such a member is declared with **`x-tagged-by`**, naming a sibling member that carries the
representation tag:

```json
"content":  { "description": "…", "x-tagged-by": "encoded" },
"encoded":  { "type": "string", "x-known-values": ["base64", "json"] }
```

Normative rules:

- The tag member MUST be a sibling in the same object, an open string vocabulary (§2.2 rule 1),
  and MUST include **`base64`** among its known values — that is what guarantees a tagged
  member can always carry arbitrary octets, whatever else its vocabulary grows.
- **`base64` means exactly §2.4's projection**, everywhere it appears: the member holds a
  string, and its value is the base64 of an octet sequence. This is the single fixed point the
  pattern buys; every other tag value is the defining design's business.
- An **absent tag** means the member holds its natural JSON value, not bytes. The tag member is
  therefore not `required`, and a reader that finds no tag MUST NOT attempt to decode.
- A member MUST NOT carry both `x-tagged-by` and `contentEncoding`: it is either statically
  bytes or tagged, never both.
- Readers MUST apply the same open-discriminator policy as everywhere else (§2.2 rule 3): an
  unrecognised tag value is surfaced by name, never coerced to a default and never assumed to
  be text.

What is frozen here is the *tag vocabulary*, not the per-call choice (§11.2): a tag value's
meaning is fixed once published, the vocabulary only grows, and `x-tagged-by` itself cannot be
added to or removed from an existing member. A document may freely send `content` as JSON in
one interaction and as base64 in the next — that is the point of the pattern.

### 2.6 Where these rules bind

**One rule, protocol-wide.** Most payload bytes in v1 travel inside documents this
specification deliberately does not define (§8.1) — interaction specifications, contract
documents, event payloads. Those documents MUST carry their byte-valued members by one of these two forms,
so that a single decoding rule holds everywhere and the engine is never translating between
per-design conventions. Design 2.5 inherits the pact v4 body shape (`content`, `contentType`,
`contentTypeHint`, `encoded`), which is exactly the tagged form with `encoded` as its tag and
`base64` carrying its specified meaning; the alignment is intended, not coincidental.

Nothing above mentions how a frame is written on the wire. The model is the contract; the
encoding is negotiable (§3.4), and the base64 projection is what the *JSON* encoding does with
a bytes member — an encoding with a native byte-string type writes it directly, and the
document is the same document either way. See
[ADR 0006](../../decisions/0006-bytes-in-the-document-model-and-negotiated-frame-encoding.md).

### 2.7 Display text and its segments

Some members are text the engine writes for a person: a plan's text forms, the `can-i-deploy` page,
a mismatch's message. The engine writes them so that every host says the same words. A host that
styles them needs to know what each piece of the text *is*, and should not have to parse it to
find out ([ADR 0054](../../decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md)).

- **Asked for.** A host that wants segments declares the `segments` capability in `engine/hello`
  (§5.3). The engine declares it too, and from then on, for that pipe, every member below has a
  sibling. Without the host's declaration nothing changes, on the wire or in its size.
- **The sibling.** A display member `X` has `X-segments` beside it: `text` has `text-segments`,
  `message` has `message-segments`. It is a list of `{ text, kind? }` whose texts, joined, are
  exactly `X` ([`display.schema.json`](schemas/v1/display.schema.json)). A host MAY check this, and
  MUST print `X` as it is when it fails. The segments are flat: no piece is inside another.
- **The kinds.** `kind` names what a piece is, never how it looks; a piece with none is plain text.
  The vocabulary is open (`x-known-values`), and a host prints a kind it does not know as plain text.
  v1 knows outcomes (`pass`, `fail`, `warn`, `review`, `quiet`), references (`path`, `code`,
  `heading`), values (`string`, `number`, `literal`), and the plan grammar's pieces (`label`,
  `action`, `operator`, `annotation`, `arrow`). Each host maps them to its own look, so the engine
  still never styles (plan-grammar spec §3.3).
- **The members that carry them in v1:** `verification/explain`'s `text` and `executed.text`, the
  `verification/executed-plan` event's `text`, `subsumption/decide`'s `text`, and the `message` of
  each mismatch in `verification/explain`'s `executed.mismatches` and in a
  `verification/interaction-result` event. Other display members gain segments under these same
  rules when a host needs them.
- **One writer.** The engine writes a member's text and its segments together, so they cannot
  disagree. A plan's segments are what plan-grammar spec §3.3's tokens of its text say each piece
  is, and the corpus runner holds every recorded text form to that.

## 3. Byte-pipes and framing

One protocol, three pipes (ADR 0002/0003). Each pipe carries the same frames (§4) and is
**frozen**: the pipe interface itself never grows; all evolution happens inside the frames.

### 3.1 WASM component / core module

The canonical WIT world is a single function:

```wit
call: func(request: list<u8>) -> list<u8>;
```

(with the equivalent three-function shim — create, call-with-buffer, free — on the zero-import
core module and the C ABI; see ADR 0003.) One request frame in, exactly one response frame
out, strictly serial per instance. Event frames never appear on this pipe; event delivery is
by polling (§9). The bytes are exactly one frame, in the pipe's negotiated encoding (§3.4) —
UTF-8 JSON unless another was negotiated — with no framing header: the buffer length
delimits the frame.

### 3.2 Subprocess (stdio)

`janus-engine` speaks LSP-style framing on standard I/O:

- Each frame is preceded by a header section: `Content-Length: <bytes>\r\n`, optionally other
  headers, then `\r\n`. The body is exactly `Content-Length` bytes in the frame's encoding —
  `Content-Type: application/json; charset=utf-8` when the header is absent (§3.4). Receivers
  MUST ignore unknown headers. The declared length, not the frame's own syntax, delimits the
  stream — a malformed body is reported in-band (§4.4) and the stream stays in sync (spike
  1.3, finding 6).
- **stdout carries only protocol frames.** Logs and diagnostics go to stderr. The engine MUST
  ensure nothing else in its process writes to stdout (spike 1.3, finding 8).
- **The engine treats stdin as its lease on life**: on stdin EOF the engine MUST release all
  sessions and exit promptly (exit code 0) even if no `shutdown` was received. This is the
  orphan-prevention mechanism — it is normative engine behaviour, not host hygiene (spike
  1.3, finding 2). Hosts SHOULD additionally apply ordinary kill-escalation to a wedged
  process; that is host hygiene, not protocol.
- Hosts MAY pipeline requests without waiting for responses; correlation is by frame id
  (§4.1). The engine MAY respond out of submission order, subject to the per-session ordering
  rule in §7.

### 3.3 Native (CLI in-process)

The CLI links the kernel directly and calls the same dispatch entry point with the same
frames. No additional rules; it is pipe 3.1 without the WASM boundary.

### 3.4 Frame encoding

The schemas govern the *document* (§2.4), not the bytes it is written as. How a frame is
written is a separate, negotiated axis, and v1 defines exactly one value on it.

- **JSON is the mandatory baseline.** Every engine and every host MUST implement UTF-8 JSON.
  A pipe that negotiated nothing else carries JSON.
- **The handshake is always JSON.** The `engine/hello` request and its response are UTF-8
  JSON on every pipe whatever is negotiated, so a party can always start the conversation
  without knowing anything about its peer.
- **Negotiation.** The host declares the `encoding` capability (§5.3) listing what it
  accepts, in preference order; the engine names its choice in `HelloResult`. The engine MUST
  choose either an encoding the host offered *and* the engine implements, or `json`.
  Negotiation therefore cannot fail and has no error code: both parties implement the
  baseline by definition.
- **Scope.** The selection governs every frame after the hello response, for the life of the
  pipe. It is not per-frame and is not renegotiable.
- **Naming the encoding on the wire.** On stdio, the `Content-Type` header names it
  (`application/json; charset=utf-8` when absent), following the LSP precedent. The call
  pipes (§3.1, §3.3) have no header, so the negotiated value governs unqualified. A party MAY
  sniff the first byte to *diagnose* a mismatch — a JSON frame always begins `{` (0x7B) —
  but MUST NOT use sniffing in place of negotiation.
- **JSON is always sufficient.** An engine MUST be able to run any complete session in JSON.
  This is not a courtesy: it is what makes a captured wire trace reproducible in text, keeps
  the transcripts in [`examples/`](examples/) authoritative rather than illustrative, and
  guarantees a debuggable path exists when a binary encoding misbehaves. Hosts SHOULD offer a
  way to force JSON regardless of what they would otherwise negotiate.
- **Semantics are encoding-independent.** Any observable behaviour that differs between two
  encodings of the same document is a bug, not a feature of the encoding. An SDK offering
  more than one MUST pass the conformance suite (design 2.9) in each.

Encoding names are an open vocabulary. v1 defines `json`. Adding a second encoding is
additive and capability-gated (§11.2) and does **not** bump the protocol version — which is
why the axis is specified now and no binary encoding is adopted yet. The reasoning, the
candidates, and the evidence that would settle it are in
[ADR 0006](../../decisions/0006-bytes-in-the-document-model-and-negotiated-frame-encoding.md).

## 4. Frames: the protocol envelope

Schema: [`schemas/v1/frame.schema.json`](schemas/v1/frame.schema.json). A frame is a single
JSON object discriminated by its `type` member — an open discriminator with three values
defined in v1: `request`, `response`, `event`.

### 4.1 RequestFrame

```json
{ "type": "request", "id": "r-42", "op": "consumer-session/add-interaction", "body": { … } }
```

- `id` (string, required): correlation id, chosen by the host, non-empty, unique among the
  host's in-flight requests on this pipe. The engine treats it as opaque.
- `op` (string, required): the operation name — an open vocabulary, namespaced
  `<area>/<verb>` (§8). An engine receiving an unknown or unsupported `op` MUST respond with
  error code `operation-unsupported`, naming the op in `details` (never silence — spike 1.1,
  E3).
- `body` (object, required): the operation's request document, governed by the operation's
  schema. Operations with no parameters take `{}`.

### 4.2 ResponseFrame

Exactly one response per request, carrying exactly one of `ok` or `error`:

```json
{ "type": "response", "id": "r-42", "ok": { … } }
{ "type": "response", "id": "r-42", "error": { "code": "…", "message": "…", "details": { … } } }
```

- `id` echoes the request's id.
- `ok` (object): the operation's result document, governed by the operation's schema.
- `error` (object): an `EngineError` (§10). Errors are values: this is the *only* way an
  operation fails.

### 4.3 EventFrame

```json
{ "type": "event", "event": { "stream": "…", "seq": 3, "kind": "…", "payload": { … } } }
```

Event frames occur only where push delivery has been negotiated (§9; stdio pipe only). Under
the default poll model the same `Event` objects travel inside `ok` documents. The `Event`
shape and its semantics are specified in §9.

### 4.4 Malformed frames

If a frame's body is not valid JSON or violates the frame schema, the engine responds with an
error frame with code `malformed-frame`. A frame may also be valid JSON the engine does not read:
an engine MAY bound how deeply a frame nests (`janus-engine` reads 128 levels), and answers a deeper
one the same way. The engine SHOULD answer with the offending frame's `id` when it can be recovered,
as it can from a frame that is only too deep. When it cannot be, the response carries `"id": ""`.
Such an error is pipe-level: it names no request, and the request it is about gets no other answer.
A host MUST NOT leave a request waiting on it. It fails every request outstanding on the pipe with
that error, which is the one request when the host sends them one at a time. On the stdio pipe the
engine then continues reading at the next header boundary (the framing, not the JSON, delimits the
stream); on the call pipes the error is simply the returned frame.

### 4.5 Unknown frame types

A party receiving a frame whose `type` it does not know MUST NOT crash. On a call pipe the
engine returns `malformed-frame` (an unknown type cannot be dispatched); on stdio a receiver
MUST ignore the frame apart from logging. Parties MUST NOT send frame types the peer has not
declared support for (new frame types arrive as negotiated capabilities, §5.3).

## 5. Handshake, version and capability negotiation

Schema: [`schemas/v1/hello.schema.json`](schemas/v1/hello.schema.json).

### 5.1 The `engine/hello` operation

The first request on every pipe MUST be `engine/hello`. Any other operation before a
successful handshake is answered with error code `handshake-required`.

Request body (`Hello`):

```json
{
  "protocol-versions": [1],
  "host": { "name": "janus-ts", "version": "0.1.0" },
  "capabilities": { }
}
```

- `protocol-versions`: the protocol major versions the host can speak, in preference order.
- `host`: identification, for diagnostics only; semantics MUST NOT depend on it.
- `capabilities`: what the host can do (§5.3).

Result (`HelloResult`):

```json
{
  "protocol-version": 1,
  "engine": { "name": "janus-engine", "version": "0.1.0" },
  "capabilities": { }
}
```

The engine picks the first version in `protocol-versions` it supports; all subsequent frames
on the pipe are governed by that version's schemas — and written in the encoding it selected
(§3.4), the hello exchange itself always being JSON. If it supports none, it MUST respond with
error code `protocol-version-unsupported` and list its supported versions in
`details.supported` (spike 1.3 scenario), then keep the pipe usable so the host can report a
good error — the host is expected to shut down after such a failure.

### 5.2 Version semantics

The protocol version is a single integer, incremented only for changes the compatibility
policy (§11) classifies as breaking. Additions — new operations, event kinds, error codes,
optional members — do **not** bump it; they are discovered via capabilities and the
open-world rules. An SDK pinned to protocol N can expect engine N+k to speak N verbatim
(§11.2).

### 5.3 Capabilities

`capabilities` is an object whose member names are an open vocabulary; each member's value is
an object (its shape is defined where the capability is defined; `{}` when mere presence is
the signal). Absence of a member means the capability is not available. Both sides MUST
ignore unknown capability names.

Capabilities defined in v1:

| Name | Declared by | Meaning |
|---|---|---|
| `push-events` | both | On the stdio pipe: sender may deliver events as EventFrames instead of waiting to be polled (§9). Effective only when both sides declare it. |
| `encoding` | both | Frame encoding negotiation (§3.4). Host: `{ "accepts": [name, …] }` in preference order. Engine: `{ "selected": name }`. Absent on either side means `json`. |
| `provider-shape-recording` | engine | The `provider-shape-session/*` operations (§8.5) are available. Value `{}` — presence is the whole signal. |
| `subsumption-check` | engine | The `subsumption/*` operations (§8.6) are available. Value `{}` — presence is the whole signal. |
| `broker` | engine | The engine has a Pact Broker client: a `broker` source for `verification/verify`, its `publish` option, and the `broker/*` operations (§8.7, ADR 0032). Value `{}`. Only native embeddings register one; without it those answer `component-unavailable` naming `broker`. |
| `components` | engine | Which component loaders this embedding has, and which components are compiled into it: `{ "loaders": ["in-tree", "wasm", …], "in-tree": [ { "name": "json", "version": "1.0.0", "interfaces": ["content"] }, … ] }` (design 2.6 §10.1, ADR 0013, ADR 0122). Always present; `["in-tree"]` alone means `config.components`/`target.components` can name nothing that is not compiled in. Each `in-tree` entry is what that built-in's own handshake declares, in name order: what a requirement is satisfied by without a declaration. |
| `config-loading` | engine | The engine's host can load a project configuration: `config/load` (§8.8, ADR 0055). Value `{}`. Only native embeddings register a loader; without it `config/load` answers `component-unavailable` naming `config-loader`. |
| `contract-text` | both | A contract crosses the boundary as its text (§8.9, [ADR 0063](../../decisions/0063-carry-a-contract-across-the-engine-boundary-as-its-text-and-pin-how-numbers-are-written.md)). Value `{}`. Engine: wherever a request carries a contract or a v1–v4 pact, it may carry the document's text. Host: it wants an outbound contract as its canonical text, `contract-text` in place of `contract`. |
| `background` | engine | The engine can run work beside the frame stream: a transport's exchange loop, a verification run, a broker session's work ([ADR 0062](../../decisions/0062-run-the-engines-background-work-on-threads-its-embedding-provides-and-serve-mocks-with-hyper.md)). Value `{}`. Only native embeddings provide it; without it `consumer-session/start-transport`, `verification/verify` and the `broker/*` operations answer `component-unavailable` naming `background`, after the request and its documents are checked. |
| `contract-writing` | engine | The engine's host can write a contract file, merging into what it holds: `finalise`'s `write` (§8.2, [ADR 0065](../../decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)). Value `{}`. Only native embeddings register a writer; without it a `write` answers `component-unavailable` naming `contract-writer`. |
| `test-verdicts` | both | The consumer's test verdict reaches the engine (§8.2, [ADR 0064](../../decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md)). Value `{}`. Engine: it has `consumer-session/report-variant`. Host: it reports every variant it runs, so in the sessions it creates an exercised variant with no report is `not-reported`, and an `add-interaction` the session refused withholds the contract. |

Optional operations and future frame types are gated the same way: an engine that implements
an optional area declares it as a capability; a host MUST NOT rely on operations behind a
capability the engine did not declare.

## 6. Engine lifecycle: shutdown and liveness

- **`engine/shutdown`** (request body `{}`): the engine MUST release all sessions, respond
  `ok: {}`, and then exit (subprocess) or become inert (call pipes: any subsequent call
  returns error `engine-shut-down`). The response is sent *before* exit so hosts can
  distinguish clean shutdown from a crash.
- **stdin EOF** (stdio pipe): equivalent to `shutdown` with no response, per §3.2.
- There is no keep-alive/ping operation in v1: on the call pipes liveness is trivial, and on
  stdio process liveness is observable by the host. If a need appears it arrives as a
  capability, not a version bump.

## 7. Sessions

### 7.1 The only resource

A **session** is the unit of engine-side state a host can hold: everything the engine
allocates on a host's behalf — interaction handles, compiled plans, running transports,
captured traffic, event streams — belongs to exactly one session and is released when that
session ends. Consequences, normative:

- No operation returns a resource that needs its own cleanup call. Handles, endpoints and
  stream ids are plain identifiers scoped to their session; they become invalid when the
  session ends, and there is no operation to release one individually.
- A session ends in exactly one way per kind: a consumer session by
  `consumer-session/finalise`; a verification session automatically when its run reaches a
  terminal event (§9). `engine/shutdown` and stdin EOF end all sessions.
- Session ids are engine-assigned opaque strings, unique within the life of the pipe.
  Operations targeting a session carry it as the `session` member of `body`. An unknown or
  already-ended session id is answered with error `session-not-found` — hosts holding stale
  ids get a named error, never undefined behaviour.

### 7.2 Ordering and concurrency

Operations that target the same session are executed in submission order. Operations on
different sessions, and session-less operations, MAY be processed concurrently and answered
out of order (stdio pipelining, §3.2). A host that needs cross-session ordering sequences its
own requests.

### 7.3 Session kinds

v1 defines four kinds:

- **Consumer session** (§8.2): drives mock/stub endpoints and message emission during a
  consumer test run, accumulates per-interaction verification status, and produces the Janus
  contract document at finalisation.
- **Verification session** (§8.3): one provider-verification run. Created by
  `verification/verify`, reports progress as events, ends itself at the terminal event.
- **Provider-shape session** (§8.5): accumulates what a provider's own tests produced into a
  provider-shape document. Created by `provider-shape-session/create`, ended by its
  `finalise`. It holds no transport and runs nothing — it is a place to put evidence.
- **Broker session** (§8.7): one exchange with a Pact Broker. Created by
  `broker/publish-contracts`, `broker/publish-provider-shape` or `broker/check-contracts`, reports
  on its stream, ends itself at the terminal event, as a verification session does.

New session kinds arrive as new operations plus capabilities, not as changes to existing
ones: the provider-shape session is the worked example, behind the `provider-shape-recording`
capability (§5.3) and adding nothing to the two kinds that came before it.

### 7.4 Passive and emissive interactions

From spike 1.5: mocking is the inbound loop, driving is the outbound call, and the difference
between an HTTP interaction and a message interaction is *direction, not kind*. Each
interaction in a consumer session is, per its transport binding (design 2.2/2.5), either

- **passive** — the engine arms the interaction and *waits for the application under test*
  to initiate (HTTP request to a mock endpoint, sync message consumed from a topic the
  engine serves); or
- **emissive** — the engine *delivers on command*: `consumer-session/serve-variant` causes
  the interaction's message to be produced now (message-consumer tests).

The operation surface is identical in both modes; only the semantics of `serve-variant`
differ (§8.2). The passive/emissive tag lives in the interaction specification's transport
binding, not in the protocol envelope.

## 8. Operation set

Operation names are namespaced `<area>/<verb>`, kebab-case. v1 defines the areas `engine`
(§5–6), `consumer-session`, `verification`, `provider-shape-session`, `subsumption`, `upgrade`,
`broker`, `config` and `events` (§9). The vocabulary is
open: new operations may be added within a protocol version, gated by capability when a host
must know in advance (§5.3); unknown operations are answered with `operation-unsupported`.

Request and result body schemas: one schema file per area under
[`schemas/v1/`](schemas/v1/), with per-operation `$defs` named `<Verb>` / `<Verb>Result`.

### 8.1 Documents the protocol carries but does not define

Several operation bodies embed documents whose shape is owned by other Phase 2 designs. The
protocol treats them as objects governed elsewhere, and this spec MUST NOT constrain their
interiors:

| Document | Owner |
|---|---|
| interaction specification (with shapes) | designs [2.2](../shape-language/spec.md) (shape language), and 3.2 (document model) |
| variant descriptor, selection report, sampling policy | design [2.3](../variant-semantics/spec.md) (variant semantics); protocol requires only `id` |
| matching plan (pretty/`--executed` forms) | design 2.4 (plan grammar) |
| Janus contract (v1–v4 pact read/convert, contract read/write) | design 2.5 |
| endpoint descriptor, transport options | design [2.6](../component-interfaces/spec.md) (component interfaces); open documents per spike 1.5 |

Two rules bind these documents even though their shapes do not belong here: they follow the
open-world authoring rules (§2.2), since they cross the same boundary and face the same
version skew; and their byte-valued members use one of the two bytes forms of §2.4–2.5, so
that decoding a payload never depends on which design authored the document around it.

### 8.2 Consumer sessions — `consumer-session/*`

Schema: [`schemas/v1/consumer-session.schema.json`](schemas/v1/consumer-session.schema.json).

| Operation | Body → Result |
|---|---|
| `consumer-session/create` | `{ config, events? }` → `{ session, stream? }` |
| `consumer-session/add-interaction` | `{ session, interaction }` → `{ handle }` |
| `consumer-session/add-pact-interaction` | `{ session, pact }` → `{ handle, findings? }` |
| `consumer-session/variants` | `{ session, handle }` → `{ variants }` |
| `consumer-session/start-transport` | `{ session, transport, options? }` → `{ endpoint }` |
| `consumer-session/serve-variant` | `{ session, handle, variant }` → `{ parts? }` |
| `consumer-session/report-variant` | `{ session, handle, variant, status, reason? }` → `{ result }` |
| `consumer-session/finalise` | `{ session, write? }` → `{ results, contract?, written?, refused? }` |

- **`create`**: `config` names the consumer and provider (`{ "consumer": { "name": … },
  "provider": { "name": … } }`) plus open, additive options. Returns the session id.
  `config.components` carries the project's declared components (design 2.6 §10.2) as a loader
  resolved them (design 2.7 §7.1): the engine reads no configuration file, so a host that read
  `consumer.janus.yaml` hands its `components` over here. The engine loads them before answering, and
  a component that cannot be loaded — no loader for its source, a failed handshake, a name that
  collides — fails the `create` with `component-unavailable` naming it. They belong to the session
  and end with it.
  `config.plugin-bridge` says how to start a bridge for each pact plugin a `using_plugin` step names, as
  `verification/verify`'s `options.plugin-bridge` does (§8.3). It is loaded when a step first names the
  plugin, and one that `components` declares is used instead.
  `config.redaction` is `{ add?, keep? }`, each a list of paths (`request.headers.x-api-key`;
  contract-file spec §5.6): `add` names members the contract records redacted beyond the ones the
  transport declares as credentials (component-interfaces spec §5.8), and `keep` names members to
  record as they are, a fixed token a provider's test environment accepts. A path that does not parse
  fails the `create` with `malformed-frame`, whose `details.problems` point at it. Nothing the session
  reports, a rejected request's mismatches included, repeats a value found under a member the
  transport declares or `add` names, kept or not ([ADR 0074](../../decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)).
  `events: true` asks the engine to tell each request the session's transports receive, and what
  became of it, on a stream the answer names as `stream` (§9.6, staged plan S3.5): what a host
  surfaces while its test is still running, which `report-variant`'s answer says only once the test
  has ended. Without it, the session has no stream.
- **`add-interaction`**: submits one complete interaction specification. The engine
  validates it and compiles what it needs; a rejected spec is a structured error
  (`interaction-invalid`) whose `details` carry positions a DSL can surface — errors good
  enough for an SDK user are a stated goal (plan 3.2). The returned `handle` identifies the
  interaction within this session.
- **`add-pact-interaction`** ([ADR 0066](../../decisions/0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md)):
  adds a v1–v4 interaction as a consumer library builds it through `pact_ffi`, so a compatibility
  facade over pact-js, or any library built on the FFI, records its builder calls rather than making
  them. `pact` is `{ specification?, steps }`: `specification` is `V2`, `V3` or `V4` (the default),
  the version the library would write, and `steps` the calls it makes, in order, each `{ call, … }`
  named after the FFI function without its `pactffi_` prefix. The engine applies them as the FFI
  does to an interaction that starts empty, then converts the interaction as `upgrade/pact` converts
  a pact's (contract-file spec §8), and adds the result as `add-interaction` adds an interaction
  specification: the `handle` is an ordinary interaction's, and a refusal withholds the contract as
  `add-interaction`'s does. Its selection is the one `upgrade/pact` records: `variants` answers one
  variant, `base`, whose assignment pins no dimension (variant-semantics spec §9), whatever policy
  is asked for, so the test runs against the example and an `each-like` admits any length its rule
  does. `findings` is the conversion's (contract-file spec §8.4), each `path` a
  pointer into the built v4 interaction and each `target` into the interaction specification it
  became, present when there is any. A value the FFI takes as integration JSON in a string is that
  JSON value, a string being the text as given; a file the FFI would read is its name and its
  octets, base64-encoded, since the engine reads no file. `part` is `request` or `response`. The
  calls and their arguments:

  | `call` | Arguments |
  |---|---|
  | `upon_receiving` | `description` |
  | `given` | `description` |
  | `given_with_params` | `description`, `params` |
  | `with_request` | `method`, `path` |
  | `with_query_parameter` | `name`, `index` (default 0), `value` |
  | `with_header_v2` | `part`, `name`, `index` (default 0), `value` |
  | `response_status_v2` | `status` |
  | `with_body` | `part`, `content_type?`, `body` |
  | `with_binary_file` | `part`, `content_type`, `body` (base64) |
  | `with_matching_rules` | `part`, `rules` |
  | `with_binary_body` | `part`, `content_type?` (default `application/octet-stream`), `content_type_header?` (default `true`), `body` (base64) |
  | `with_generators` | `part`, `generators` |
  | `with_multipart_file_v2` | `part`, `content_type`, `file`, `contents` (base64), `part_name?` (default `file`), `boundary?` |
  | `new_async_message`, `new_message` | `description` |
  | `new_sync_message_interaction` | `description` |
  | `message_expects_to_receive` | `description` |
  | `message_given` | `description` |
  | `message_with_contents` | `content_type?` (default `text/plain`), `body` or `contents` (base64) |
  | `message_with_metadata_v2` | `name`, `value` |
  | `using_plugin` | `plugin`, `version?` (default the newest installed) |
  | `interaction_contents` | `part`, `content_type`, `contents`, `library?` (`pact-jvm`, `pact-rust`), `content_type_header?` (default `true`) |
  | `create_mock_server_for_transport` | `transport` |

  The steps build an HTTP interaction unless the first is one of the three that begin a message
  (staged plan S2.5c), which no later step may be. `new_async_message` and `new_message` begin an
  asynchronous message and `new_sync_message_interaction` a synchronous one, each converted as
  `upgrade/pact` converts a message ([ADR 0067](../../decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)),
  so `serve-variant` answers its example as `parts`. `upon_receiving`, `given`, `given_with_params`,
  `with_body`, `with_binary_file`, `with_binary_body`, `with_matching_rules` and `with_generators`
  apply to a message as the FFI's message branches do: a synchronous message's `response` body is
  one more response, and its `response` rules and generators reach every response so far.
  `with_binary_body` sets the octets as they stand, with no rule and no integration JSON read from
  them, and gives an HTTP part with no `Content-Type` header one, as the FFI does, unless
  `content_type_header` is `false`, which types the body without one. So it gives a message's
  metadata the body's `contentType`, unless `content_type_header` is `false`, which types the body
  without it, as pact_consumer's builders do
  ([ADR 0130](../../decisions/0130-hand-pact-consumers-messages-to-the-test-as-the-engine-serves-them.md)). `with_generators` merges generators by category as a pact writes them, so a library
  that builds its own rules, as pact-jvm's DSL does, sends what it built
  ([ADR 0070](../../decisions/0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md)). `message_with_contents` and `message_with_metadata_v2` apply
  to an asynchronous message, and a call for another kind of interaction is refused, but for
  `message_with_metadata_v2` on a synchronous message, which the FFI ignores.

  `using_plugin` and `interaction_contents` have a pact plugin configure the interaction, through its
  bridge ([ADR 0115](../../decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)).
  Each plugin the steps use is loaded before any step is applied, and its bridge stays for the session.
  `interaction_contents` asks the first plugin this interaction uses that claims `content_type` to
  configure `contents`, JSON the plugin defines, through the bridge's `configure-contents`, and sets up
  its answer as `pactffi_interaction_contents` does for each kind of interaction. A type that no plugin
  claims is set up as the FFI's core does. The pact configuration is what the plugin gave for this
  interaction alone, and the contract names the plugin (contract-file spec §7.1). A response body or a
  message that is the plugin's and has generators is filled through `generate-content` each time it is
  served. The written octets are recorded, and served if it cannot be filled
  ([ADR 0116](../../decisions/0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)).
  A plugin's field-level generator there is `interaction-invalid`. What the plugin says is wrong is
  `interaction-invalid`, pointing at the step. A plugin with no bridge is `component-unavailable`, whose
  `details.why` is `no-bridge`. So is a version of a plugin the session has loaded that is neither the one
  first asked for nor the one that was loaded, with `version`. The contract names the version that was
  loaded, whether or not a step named one.

  With `library: pact-jvm`, the contents are set up as pact-jvm's `PactBuilder` sets them up
  ([ADR 0118](../../decisions/0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md)):
  - An HTTP interaction keeps each part's plugin configuration under that part's name. Every part of a
    message has the configuration given for all of them, merged into itself once for each part after the
    first. Objects are merged and lists are joined.
  - The pact configuration is the answer's and each part's, and is kept only if a part has configuration.
  - An HTTP body's `Content-Type`, when the part has none, is the type the plugin answered with, its
    parameters by name and each after `; `.
  - An asynchronous message keeps its metadata rules.
  - A type no plugin claims is the contents' `body`, as JSON or text with the type of pact-jvm's core
    content matcher for it, and no header. With no such matcher, it is all the contents, as JSON. A
    synchronous message ignores both.

  With `library: pact-rust`, they are set up as pact_consumer's builders set them up
  ([ADR 0131](../../decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)):
  - An HTTP part takes the contents that name it, else the contents that name no part. Its `Content-Type`,
    when the part has none, is `content_type` as the step names it. Its plugin configuration is kept under
    the part's name, deep-merged with the other part's.
  - An asynchronous message is the first contents, with the body's rules and not the metadata's, and
    records that contents' own configuration.
  - A synchronous message's request and responses are the contents that name them, each response with the
    request's generators, and it records the request's configuration.
  - The pact configuration is the part's with the answer's, and a synchronous message's the answer's alone.
  - A type no plugin claims is set up as each builder's core does: an HTTP part as the FFI's core does; a
    message's `contents`, as JSON, is its body; a synchronous message's `request` is its request's body
    and its `response`, or each element of it, a response's.

  Any other `library` is `interaction-invalid`. With any set-up, no header is added when
  `content_type_header` is `false`.

  `create_mock_server_for_transport` does what that FFI call does to an interaction: gives it the
  transport if it has none ([ADR 0117](../../decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)).
  `start-transport` starts the mock. The interaction is then recorded as the exchange its plugin's
  bridge drives (contract-file spec §7.1). A transport that none of the plugins the interaction uses
  provides is `interaction-invalid`, where the FFI logs an error and starts no mock. The recorded pact names the session's
  consumer and provider.

  Two things differ from the FFI. A multipart boundary not given is derived from the part, so the
  same test records the same bytes on every run, and a part's `Content-Type` is the call's
  `content_type`. A step the engine does not make, or cannot read, is `interaction-invalid`, each
  problem pointing at `/pact/steps/<n>`.
- **`variants`**: the variants the engine has *selected* for this interaction (design 2.3),
  in run order, for variant-driven test loops — the sample, not the whole space, with a
  sibling `report` describing how it was chosen. An optional `policy` in the request
  overrides the session's sampling policy for this call. Each variant descriptor carries at
  least `id`; everything else is 2.3's.
- **`start-transport`**: starts a transport component instance for this session (`transport`
  is an open vocabulary: `"http"`, …). The result `endpoint` is an **open descriptor
  document** — host/port for HTTP, broker/topic details for messaging — never assumed to be
  a URL (spike 1.5, finding 1). A session MAY start several transports. A served transport is
  driven by an exchange loop that runs beside the frame stream, behind the `background`
  capability (§5.3).
  - **A kind that hosts its own mock** ([ADR 0117](../../decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md),
    component-interfaces spec §5.3.1), such as a pact plugin's `grpc`, is started with what it serves:
    every variant of its kind armed at that point. A host therefore calls `serve-variant` for each one
    first. With none armed, `start-transport` is `operation-unsupported`. While the mock runs, so is
    `serve-variant` for its kind. It has no exchange loop, so it needs no `background` and tells no
    `consumer-session/exchange` events. The first `report-variant` for a variant it serves stops and
    judges it, or else `finalise` does. What it found is the result of every variant it served, and each
    one is then disarmed. If it cannot be asked, every one of them fails. A mismatch `at` a credential
    member (component-interfaces spec §5.8) has its `expected` and `actual` values removed from
    everything reported, and so are the values the pact it was given has there.
- **`serve-variant`**: for a **passive** interaction, arms the given variant on every started
  transport of the interaction's kind, until the variant is reported, the handle is armed again,
  or the session ends ([ADR 0069](../../decisions/0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md)).
  For an **emissive** interaction, delivers now: the engine produces the message for that variant
  through the bound transport (or the hook path, design 2.7). Multiple interactions may be
  armed concurrently; re-arming a handle with a different variant replaces the previous
  arming. Each arrival on a transport is matched against every arming on it, and goes to an arming
  it matches: of several, the one whose match passed the most plan actions, then the first armed.
  An arrival that matches none goes to the arming it came closest to (the fewest mismatches, then
  the most actions passed, then the first armed), whose variant it fails, and the transport rejects
  it. Every arrival an arming takes is one more exchange of its variant, so a test may call it as
  often as it likes. An arrival with nothing armed is refused and fails nothing.
  - **With nothing to deliver it** ([ADR 0067](../../decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)):
    when no transport of an emissive interaction's kind is started in the session, the answer is
    `parts`, the variant's message for the host to hand to its test: every part, with each
    generator's fresh value filled as a mock fills a reply's, in the form a transport carries. A slot
    whose type the interaction declares is its octets, encoded by that type's content component and
    labelled with it; any other slot is its value as it stands. The variant is exercised, and its test's
    verdict (`report-variant`) decides it. A synchronous message's `parts` hold its `request` and its
    `message`, and no request is matched, since nothing sent one.
  - **A message converted over a transport that hosts its mock** (ADR 0117) also answers `parts`: its
    `message`, and a synchronous message's `request`, each body as its plugin wrote it. Its test may
    read them. They do not exercise the variant, which only the mock can.
  - Delivering through a started transport of the kind is not built (staged plan S6.2): until it is,
    `serve-variant` for such an interaction is `operation-unsupported`, rather than claim a delivery
    it did not make.
- **`report-variant`**: the test's verdict on one variant, once its closure has ended
  ([ADR 0064](../../decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md)).
  `status` is `passed` or `failed`, and any other value counts as `failed`; `reason` is what the test
  failed with, as text, which the engine records and never reads. A report ends the variant's run: the
  engine waits for an exchange under way for that variant to be recorded, then disarms the variant if
  it is still armed, so a later request finds nothing armed. The latest report for a variant is its
  verdict. The result is the variant's `VariantResult` as `finalise` would report it now, so a host
  learns the engine's verdict in the test that ran the variant. A variant outside the interaction's
  selection is `variant-not-found`; one never served may be reported, and is `not-exercised`.
- **`finalise`**: ends the session unconditionally (transports stopped, all state
  released — even if the result is all failures) and returns per-interaction, per-variant
  results. The `contract` member — the Janus contract *document*; persistence is the host's
  business, unless it asked for the file to be written (`write`, below) — is present iff every interaction verified successfully on every variant design 2.3's
  sampling requires it to exercise (an unexercised required variant is `not-exercised`, which
  withholds the contract exactly as a failure does). To a host that declared `contract-text`, it is
  `contract-text` instead, the contract's canonical text (§8.9).
  Unmatched-request and missed-interaction detail rides in `results`.
- **`finalise`'s `write`** (ADR 0065), behind `contract-writing` (§5.3): `{ path, mode? }` asks the
  engine's host to write the contract to the file at `path`, which is absolute (a relative one is
  `malformed-frame`); its directory is created. When the session produces a contract, the answer
  carries `written`, the path, in place of `contract` and `contract-text`. When it withholds one,
  nothing is written and the file is left as it was. `mode` is `merge`, the default, or `overwrite`.
  - **`merge`** joins the file's interactions and the session's by identity (contract-file spec §4.2:
    `description` with `states`), and writes them in identity order (§2.4). Two with the same identity
    and the same canonical bytes are one. Two with the same identity and any difference, or a file that
    names another consumer or provider, is `contract-conflict`, carrying `path` and each conflicting
    interaction's `description` and `states`, and the file is left as it was. An empty or absent file
    is written as new; a file that is not a contract fails as reading one does, with `path` in
    `details`.
  - **`overwrite`** writes the session's contract whatever the file held.
  - The host holds an exclusive lock on the file from reading it until the new bytes are written, and
    waits for one as long as it takes, so writers in other processes merge in turn. A file it cannot
    create, read or write is `component-failed` naming `contract-writer`, with `{ message }` as
    `error`.

A variant's status in `results`, and in `report-variant`'s answer, is decided in this order: `failed`
when its test was reported failed; `failed` when its exchange failed, with the engine's `mismatches`;
`not-exercised` when nothing exercised it (variant-semantics spec §4.2); `not-reported` when the host
declared `test-verdicts` (§5.3) and no report arrived; otherwise `verified`. A reported variant's result
carries the report as `test: { status, reason? }`. A variant whose test was reported failed, and which
nothing exercised, also carries `exercised: false`: the report decides its status, and a host still
learns that nothing called the mock, which today's libraries print beside the test's own failure (staged
plan S2.6). An interaction is `failed` when any of its variants
failed, else `not-exercised` when any was not exercised, else `not-reported` when any was not reported,
else `verified`. In a session created by a host that declared `test-verdicts`, an `add-interaction` the
session refused also withholds the contract, and `finalise` lists each refusal, in order, as `refused`:
`{ description?, code, message }`, the description being the submitted document's when it had one.

### 8.3 Verification — `verification/*`

Schema: [`schemas/v1/verification.schema.json`](schemas/v1/verification.schema.json).

| Operation | Body → Result |
|---|---|
| `verification/verify` | `{ source, target, options? }` → `{ session, stream }` |
| `verification/explain` | `{ interaction, components?, values?, encoded?, options? }` → `{ text, plan?, executed? }` |

- **`verify`** starts a verification session and returns immediately with its session id and
  the id of the event stream on which the run reports (§9). Progress, hook activity,
  per-interaction/per-variant results and the final summary are all events; the stream's
  terminal event carries the summary document and ends the session. `source` is an open
  descriptor of where the contracts come from. Kind `"inline"`: the contract documents — Janus
  contracts or v1–v4 pacts — are in the request; reading files is the host's business, and so is a URL the host fetches itself.
  Kind `"broker"`: the run fetches the pacts for verification of `provider` from a Pact Broker,
  behind the `broker` capability (ADR 0032, which replaces this section's earlier rule that
  fetching from a broker is host business). Kind `"urls"`: the run fetches each pact by its URL,
  through the same capability (below). `target` describes the provider
  under test: transport bindings (open descriptors again) plus open options such as state-
  change configuration (design 2.7 owns hook config). Each binding is started in the `drive` role
  before `verify` answers, so options its transport cannot act on fail the call with
  `component-failed`, never the run's first request (the HTTP transport's options:
  component-interfaces spec [§5.6](../component-interfaces/spec.md#56-the-built-in-http-transports-options)).
  A binding whose kind no loaded component provides fails the call with `component-unavailable`,
  unless it is **`optional`**: then it is held, and started the first time an interaction of its kind
  is verified, if a component loaded by then provides the kind (a fetched pact's plugin bridge), and is
  no error if none ever does ([ADR
  0111](../../decisions/0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md)
  decision 4). Every instance a run started is stopped when it ends.
  `target.components` declares the project's
  components exactly as `consumer-session/create`'s `config.components` does; they are loaded, and
  the union of every contract's `requires` checked against them and the in-tree components (design
  2.6 §2.3), before `verify` answers. For message interactions, matching is
  parts-in wherever the parts come from: a wire-level transport binding and a
  `produce-message`/`consume-message` hook (design 2.7) are interchangeable sources and
  MUST produce identical results for the same parts (spike 1.5, finding 6).
  A v1–v4 message interaction is verified through the `produce-message` hooks of `target.hooks`
  (lifecycle-hooks spec §3.4, ADR 0046): they produce its `message` part, which is compared with the
  message the pact expects; it needs no transport. When no hook produces it, its result is `failed`
  with `component-unavailable`, `details.component` `hook/produce-message` and `details.reason`
  `message-not-produced`.
  With `options.report`, the run's stream also carries its report, `verification/report` events whose
  text a host prints as they arrive (§9.6, ADR 0059); `report.error-chain` says every layer of each
  error's chain in it.
  A provider state no `state-setup` hook of `target.hooks` admits is a `state-unhandled` warning, and
  the exchange runs without it; with `options.unhandled-states: "fail"` the variant fails instead,
  with `component-unavailable`, `details.component` `hook/state-setup`, `details.reason`
  `state-unhandled` and `details.state` (lifecycle-hooks spec §3.2, ADR 0058).
  A v1–v4 interaction that needs a pact-plugins plugin (its `pluginConfiguration` names one, it
  uses a matcher only a plugin the pact names provides, or the bridge of one the pact names claims one
  of its bodies' types or its `transport`,
  [ADR 0116](../../decisions/0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)) is verified through the plugin's bridge,
  `janus-plugin-bridge` (component-interfaces spec §9.3.1), when the run has one that can verify all of
  it: each body a bridged content matcher claims is compared by it, and a request body with generators is
  filled by its content generator ([ADR
  0110](../../decisions/0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md));
  one carried over a plugin's transport is driven through the kind its bridge contributes, and the
  plugin's verdict is its result (ADR 0111). With no binding of that kind, its instance is started with
  the first binding's options, the provider's, as today's verifier reaches a plugin transport at the
  provider's host and port.
  **`options.plugin-bridge`** says how to start a bridge: a component declaration but its name. Given
  it, the engine declares `pact-plugin-<name>` for each plugin a pact's metadata or a contract's
  interactions name (contract-file spec §7.1), unless
  `target.components` declares that name already; a document fetched from a broker or by URL is declared for
  when it arrives, before its requirements are checked. A contract whose bridge is not loaded is
  `component-unavailable`, as for any requirement. Otherwise a pact's interaction is refused by name before anything
  runs for it: its result is `failed` with `component-unavailable`, `details.component` naming the first
  plugin as `pact-plugin/<name>`, `details.plugins` every one, `details.reason` `pact-plugin`, and
  `details.why` what stopped it: `no-bridge`, `transport` (a plugin's transport its bridge does not
  drive), `rules` (a plugin's matching rule, S5.2g) or `kind` (ADR 0045, ADR 0110). The rest of the pact
  verifies, and the summary counts the refusal as a failure. A mismatch a plugin found carries `at`,
  where the plugin locates it inside the body, in its own words.
- **A `broker` source** names the broker (§8.7's descriptor), the provider, its
  `consumer-version-selectors` (passed to the broker as written), the provider version's
  `provider-branch` and `provider-tags`, and whether to `include-pending` and
  `include-wip-since` a date. The fetch happens in the run, so `verify` still answers at once,
  and the run reports what it fetched as a `verification/fetched` event: each pact's consumer,
  whether it is pending or work in progress, and the broker's notices. **A pending pact's
  failures are reported and do not fail the run**; a work-in-progress pact is pending, and so is
  a v4 interaction marked `pending`, from any source. Each result of a pending pact or interaction
  says `pending: true`, and is counted in `variants` like any other. A fetch
  that fails ends the run as any run that cannot complete does (§9.6), with `status: failed` and
  an `error`: `component-failed` naming `broker`, carrying the client's own error. A fetch that
  finds no pacts ends it with `status: failed` and `pacts-not-found`, unless the source says
  `require-pacts: false`.
- **A `urls` source** names pacts by `urls`, as today's verifier's `--url` and
  `--webhook-callback-url` do ([ADR
  0053](../../decisions/0053-take-todays-verifier-options-where-they-mean-what-they-did.md)), and
  the `auth` and HTTP `client` options each is fetched with, in the broker descriptor's shapes. Each
  is fetched at its URL's origin, in the run, and reported by `verification/fetched` as a broker
  source's are. None is pending. One a Pact Broker served carries its links and is published to them;
  one from anywhere else is not, and its publication is `skipped` with `reason: "not-from-a-broker"`.
  A pact that cannot be fetched ends the run as a broker fetch that fails does. A `urls` source with
  no URL is `malformed-frame`.
- **`options.stop-on-first-failure: true`** ends the run at the first failure that fails it, as
  today's `--exit-on-first-error` (ADR 0053). A pending failure does not stop it. What the run did not
  reach is not run, a source it did not finish is not published, and the summary says
  `stopped: "first-failure"`.
- **`options.publish`** (`provider-version`, and optionally `branch`, `tags`, `build-url`)
  publishes each fetched pact's result to that pact's own link when the run ends, keyed by the
  broker's interaction ids, which the run carries from the fetched documents into its results.
  Each publication is a `verification/published` event, and the summary's `publication` lists
  them. A publish that fails is reported and does not change the verdict. `publish` with an
  `inline` source is refused before the run starts: an inline document has no link to publish to.
  It is allowed with a `urls` source, whose pacts are published when a broker served them (above).
  A pact the run's filter narrowed is not published: its event and its `publication` entry have the
  outcome `skipped`, with `reason: "filtered"` (below).
- **`options.variants`** (a list of ids), or `options.variant` (one), narrows the run to those
  recorded variants (variant-semantics spec §5.1, [ADR
  0041](../../decisions/0041-refuse-a-filter-that-names-no-recorded-variant-and-report-a-narrowed-run-as-filtered.md)).
  An id that no document in the run records is refused before anything runs, as
  `variant-not-found` with the first such `variant` and the ids the documents `recorded`: by `verify`
  itself for an inline source, and for a `broker` source by ending the run right after
  `verification/fetched`, as `pacts-not-found` does. An empty list is `malformed-frame`. A run is
  **filtered** when the filter excluded at least one recorded variant, and then reports as §9.6 says.
- **`options.filter`** narrows the run by interaction, as today's verifier's `--filter-*` options do
  ([ADR 0053](../../decisions/0053-take-todays-verifier-options-where-they-mean-what-they-did.md)):
  `description`, a regular expression searched for in the interaction's description; `state`, one
  searched for in the name of any of its provider states, or `no-state: true`, an interaction with
  none; and `consumers`, the consumers whose documents are verified. An interaction is replayed when
  every member given admits it, and then each of its variants as `options.variants` admits it; the
  rest are skipped. A filter that admits no interaction of the run's documents is refused as
  `filter-matches-nothing`, with the `filter` as given and how many `interactions` there were, as
  `variant-not-found` is: by `verify` for an inline source, after `verification/fetched` for a
  `broker` one. A filter that cannot be read (a pattern that is not a regular expression, `state`
  with `no-state`, an empty `consumers`) is `malformed-frame`. A run it narrows is filtered, as above.
- **`explain`** compiles one interaction (from a spec or a contract interaction — the body says
  which) and returns the plan's pretty text form, optionally the structured plan document
  (design 2.4). It is a kernel operation precisely so no SDK builds its own (RFC). It compiles what
  a run compiles ([ADR 0050](../../decisions/0050-explain-compiles-what-a-run-compiles-and-runs-captured-values.md)):
  `components` are resolved as `verify`'s `target.components` are, the subject's requirements and
  declared content types are checked against them, and a content component's substitutions are
  compiled in (ADR 0100), so an interaction a run would refuse is refused here too, as
  `component-unavailable`. Given `values`, captured values by
  path, with `encoded` tagging any that are octets, it also runs the plan against them, with the run's
  content detection and its components' contributed actions, and returns `executed`: the verdict,
  each mismatch, and the executed text form. That is how a host matches captured values offline. A
  run's own executed plans arrive on its event stream (§9). A `variant` the interaction does not
  record is `variant-not-found`, with the `recorded` ids in its details, as a run refuses it (ADR
  0041); a v1–v4 interaction records only `base`. `options.plugin-bridge` declares a bridge for each
  pact plugin a pact or contract subject names, as it does for `verify`, so a plugin interaction is explained as a
  run verifies it, its plugin bodies compiled to their bridges' actions (ADR 0110).

### 8.4 Upgrade — `upgrade/*`

Schema: [`schemas/v1/upgrade.schema.json`](schemas/v1/upgrade.schema.json).

| Operation | Body → Result |
|---|---|
| `upgrade/pact` | `{ pact, options? }` → `{ contract, findings }` |

Converts a v1–v4 pact document to a Janus contract per design 2.5's rules (matching rules become shapes;
the single example becomes the sole variant). The pact may be its text, and to a host that declared
`contract-text` the contract is answered as its text (§8.9). `findings` lists lossy or judgement-call spots
(each with a code from an open vocabulary, a JSON pointer location and prose) so the CLI's
`upgrade` command can show its work. Session-less: conversion is pure document-in,
document-out. A document without the members every pact file has (`consumer` and `provider`
objects, an `interactions` or `messages` array) is not converted: it is `contract-invalid`, with a
problem at the empty pointer, the whole document.

`options` is open. `exclude-pending: true` leaves the pact's pending interactions out of the contract,
each reported as `pending-excluded`. Without it, each is converted without its flag and reported as
`pending-dropped`, because a contract has no pending interactions
([ADR 0051](../../decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md)).

`plugin-bridge` says how to start a bridge, as §8.3's option does, and the engine loads one for each
pact plugin the pact names. It converts each interaction that a run could verify through those bridges
(contract-file spec §7.1,
[ADR 0115](../../decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)).
Any other interaction that needs a plugin is left out, as `interaction-dropped`, saying why. A bridge
that cannot be loaded is `component-unavailable`. Without the option, nothing is loaded.

### 8.5 Provider shapes — `provider-shape-session/*`

Schema:
[`schemas/v1/provider-shape-session.schema.json`](schemas/v1/provider-shape-session.schema.json).
Behind the `provider-shape-recording` capability (§5.3); an engine that does not declare it
answers these operations with `operation-unsupported`.

| Operation | Body → Result |
|---|---|
| `provider-shape-session/create` | `{ provider, kind?, policy? }` → `{ session }` |
| `provider-shape-session/observe` | `{ session, kind?, description, states?, operation?, parts }` → `{ observations, interactions, warnings? }` |
| `provider-shape-session/finalise` | `{ session, write? }` → `{ provider-shape, written? }` |

This is the engine driven a third way: not producing a contract and not replaying one, but
accumulating what a provider's own tests produced into the artifact
[design 2.8](../subsumption-check/spec.md) §2 defines, with provenance `recorded`. What the
document *means* — and the judgements a recorder makes to produce one — belong to that design
and to task 7.2, not here.

What the protocol settles is how an answer reaches the recorder, and
[ADR 0086](../../decisions/0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md)
settles it so a provider's own test suite can use it:

- **An observation names its operation.** A provider's own tests do not know a consumer's
  description, so `operation` names what the answer was to, as shapes over the initiating part's
  slots — for HTTP a `method` and an `http:path` template (component-interfaces spec §5.11). It
  becomes the entry's `selector` (design 2.8 §2.2). `description` is what a report calls the entry,
  the provider's own name for the operation unless the test knows the consumer's words. When `parts`
  carries the initiating part, an `operation` that does not admit it is `interaction-invalid` at
  `/operation`, so a template written wrong is found where it was written. An asynchronous message
  answers no request, so its operation is shapes over the message's own slots, a metadata member
  that names its queue or topic or a member of its body that names its kind, and a synchronous
  message's is over its request ([ADR 0090](../../decisions/0090-name-a-messages-operation-by-the-message-itself-and-record-it-as-produce-message-hooks-produce-it.md)
  decision 1). Every part `operation` names and `parts` carries is checked against it.
- **An observation is an arrival.** `parts` are the transport's own, as it presents them
  (component-interfaces spec §5.9 for HTTP), a content slot carrying its octets tagged `base64` and
  labelled with its type. They are read as a verification reads what a provider answered: through
  what the session's `kind` declares (`http` unless given), and the engine's content components, so
  no host decodes a body. A kind's declarations are its transport's, or, in an embedding with no
  transport for it, what the embedding holds for the kind: the WASM engine holds `http`'s, so it
  records an HTTP provider's answers as `janus-engine` does ([ADR 0094](../../decisions/0094-hold-what-a-transport-kind-declares-apart-from-the-transport-so-an-embedding-with-none-can-record-it.md)).
  A kind nothing declares is `component-unavailable`. Only the answering part is recorded. The kind `message`, which no transport serves yet, is
  what `produce-message` hooks produce (lifecycle-hooks spec §3.4): a `message` part answering a
  synchronous message's `request`, with no outcome slots and no credential members, and a body
  with no label read by its metadata's `contentType`, else what its octets are detected as, as a
  verification reads it (ADR 0090 decision 3). An observation may name its own `kind`, so one
  session records a provider's HTTP answers and its messages into one shape (decision 4). Octets a component claims and cannot decode are
  recorded as octets, and the result's `warnings` says so.
- **Outcomes are kept apart.** The transport's outcome slots (component-interfaces spec §5.10; for
  HTTP the status) are written into the selector as `equality`, so an entry is one description, one
  set of state names and one selector, outcome included, and a 404 never widens a 200. An
  observation with no `operation` is about the consumer interaction its description names, and is
  kept as one entry, as before.
- **Credentials are withheld.** A member the transport declares a credential
  (component-interfaces spec §5.8) is recorded as present or absent, as the shape `any`.

`finalise` always produces the document. The honesty rule that makes a consumer session
withhold a contract (contract spec §2.2) has no counterpart here, and importing it would be a
category error: a contract claims a test passed, while a provider shape claims only that these
responses were produced.

With `write: { path, evidence, source }` (behind `contract-writing`, as a consumer session's
`write` is), the engine's host writes the shape to `path`, and answers `written` beside it. Several
sessions record one shape: a suite's test files, one after another or in separate workers. So the
recorder's counts are kept in `evidence`, a file of each `source`'s evidence (a
`janus-provider-shape-evidence/1` document, not one to publish). Under that file's lock, held until
the shape is written, a session replaces its own source's evidence and the shape is written from all
of them, so a test file recorded twice counts once and the shape is the one a single session
recording them all would have written. Evidence about another provider is `contract-conflict`, and
both files are left as they were.

### 8.6 Subsumption and the compatibility decision — `subsumption/*`

Schema: [`schemas/v1/subsumption.schema.json`](schemas/v1/subsumption.schema.json). Behind the
`subsumption-check` capability (§5.3); an engine that does not declare it answers these
operations with `operation-unsupported`.

| Operation | Body → Result |
|---|---|
| `subsumption/check` | `{ contract, provider-shape, components? }` → `{ report, format }` |
| `subsumption/decide` | `{ pairs, verification?, policy?, as-of? }` → `{ report, text }` |

Session-less, like `upgrade/*`: pure document-in, document-out.

- **`check`** walks one consumer contract against one provider shape and returns the
  subsumption report [design 2.8](../subsumption-check/spec.md) §6 defines. `contract` may be a
  Janus contract or a v1–v4 pact, identified rather than declared (ADR 0011) and converted with
  design 2.5's rules when it is the latter — the pact a consumer published years ago is the
  document a provider actually has, and a check only reachable by teams who had already migrated
  would be the wrong way round. `format` says which it was. A contract and a shape naming
  different providers is `document-mismatched` (§10.2), not an empty report. `components` are the project's
  declared components, loaded as `verify`'s `target.components` are: the walk compares each one's
  operators as its handshake declares their comparability, and without them a declared component's
  operators are opaque ([ADR 0102](../../decisions/0102-a-check-loads-the-components-a-project-declares-and-compares-their-operators-as-their-handshakes-declare.md)). A component that cannot be loaded is
  `component-unavailable`; a contract's `requires` is not checked, since a check runs nothing.
- **`decide`** answers the RFC's `can-i-deploy` question over documents that already exist: the
  reports `check` produced, the verification summaries a run reported (§9.6), and the policy
  layers design 2.8 §7.1 resolves. The host names the `pairs`; the engine never infers one from a
  verification result it was handed, so a question nobody asked is not answered and a pair asked
  about with nothing attached is answered honestly rather than dropped.

Two operations rather than one, because the second is the question asked at deploy time, over
inputs that came from different places and different days: `check`'s report is the artifact a
broker would store ([task 7.5](../../prototype/broker-integration-notes.md) §3), and folding the decision
into the walk would make it impossible to
ask without re-walking every tree — which is exactly the coupling design 2.8 §4.3 stores
`severity` to avoid.

**Policy arrives as a list, not a merged document.** Scalars override, `exemptions` accumulate
([ADR 0016](../../decisions/0016-subsumption-defaults-to-warn-with-mandatory-reason-exemptions.md));
a host that merged the layers itself would be reimplementing that rule, and two hosts would
eventually disagree about a team's accepted exemptions.

**The engine has no clock.** `as-of` (RFC 3339 full-date) is the date exemption expiry is judged
against, supplied by the host. Omitting it evaluates no expiry and reports every applied
exemption's date as unevaluated — the honest answer to "expired relative to when?" when nobody
said. This is also what keeps the operation's answer identical on every pipe, `wasm32-wasip2`
included.

#### The compatibility report

`decide`'s `report` is a `janus-compatibility-report/1` document — **task 7.4's own**, not design
2.8's: that specification's §1 lists combining its report with verification results as out of its
scope, and its §6.4 fixes the finding block "not the page it appears on". One pair's answer is a
`decision` (`pass`, `warn`, `block`) plus the `reasons` that produced it, one entry per fact. The
run's decision is the most severe of its pairs'.

| Reason code | Action | Raised when |
|---|---|---|
| `verification-failed` | `block` | a supplied summary's `failures` name this pair |
| `verification-incomplete` | `block` | a covering run was aborted by a hook, so what it did not reach is unknown |
| `verification-missing` | `warn` | no supplied summary covers this pair |
| `verification-filtered` | `warn` | a covering run was filtered for this pair (its `pairs` entry says `filtered`; for a summary without `pairs`, the run says `filtered`): unreplayed variants are not passing ones |
| `provider-shape-missing` | `note` | no report was attached — replay-only semantics, the RFC's per-provider adoption path |
| `interactions-not-published` | `note` | the provider published a shape, but not for every interaction (design 2.8 §6.3) |
| `subsumption-findings` | `on-finding`, or a provenance's own | at least one `finding`-severity result no exemption silenced; once for each action those results resolved to (design 2.8 §7.1, ADR 0089) |
| `subsumption-reviews` | `on-review`, or a provenance's own | at least one `review`-severity result no exemption silenced; once for each action, as above |
| `subsumption-exempt` | `note` | an exemption silenced at least one finding |
| `subsumption-advisories` | `note` | a passing field carries an exercised-coverage caveat (design 2.8 §5) |
| `exemption-lapsed` | `warn` | an exemption is past its `expires` date, so what it covered is decided again |
| `exemption-no-expiry` | `note` | an applied exemption carries no `expires` — design 2.8 §7.2's smell, surfaced here as that section requires |
| `exemption-unused` | `note` | an exemption matched nothing: either the gap closed, or the selectors never fitted it |
| `expiry-not-evaluated` | `note` | an applied exemption carries a date and no `as-of` was supplied |

The vocabulary is open (§2.2): an unknown `code` is displayed, never dispatched on, because
`action` is the part a script reads. Three rules hold across the table and are the point of it:

1. **Policy governs subsumption severities only.** `on-finding`/`on-review` resolve what a
   *subsumption* result does (design 2.8 §7.1). A verification that ran and found mismatches is a
   decided incompatibility on the evidence, and no policy or exemption list makes it a pass.
2. **A verdict is the walk's; a decision is the policy's.** An exempted finding is still a `no`,
   and `subsumption.verdict` still says so. Rewriting it would destroy the only record of what
   the checker found, which is what a team revisiting an exemption needs to read. Exempted
   findings are listed in `findings` with `disposition: "exempt"`, never dropped.
3. **A missing input is never a pass.** The one exception is a provider that published no shape,
   which the RFC makes replay-only semantics rather than an omission.

`text` is the same answer as the page a person reads: design 2.8 §6.4's block per pair — its
header line and its `provider may produce` / `consumer has only tested` lines verbatim, so the
RFC's own sketch is reproducible — with the verification line, the reasons and the decision
around it. Findings an exemption silenced carry the marker `~`, which is this page's own: design
2.8 §6.5 fixes three markers for the three severities, and an exempted finding is not a fourth
severity but a finding with a decision over it.

Errors follow design 2.8 §8's table: a document that is not one is `contract-invalid`, a `$format`
major this checker does not implement is `contract-version-unsupported`, a shape neither document
can parse is `interaction-invalid`, and a policy layer that is not a policy is `contract-invalid`
with a `/policy/<layer>/…` pointer. All of them name what was wrong with which member (§10.2).

A `block` decision is an **answer, not an error** (§10.2's own distinction): the operation
succeeded. What a `block` does to an exit code is the host's business — `janus check` maps it to
exit 1, the code it uses for "the subject failed".

### 8.7 The Pact Broker — `broker/*`

Schema: [`schemas/v1/broker.schema.json`](schemas/v1/broker.schema.json). Decided by
[ADR 0032](../../decisions/0032-speak-to-the-broker-through-protocol-operations-backed-by-a-native-host-capability.md):
the broker client is the engine's, so no host speaks the broker's API, and it is a native host
capability, so the kernel knows no HTTP.
[ADR 0093](../../decisions/0093-publish-and-fetch-provider-shapes-and-reports-through-the-engines-broker-client-found-by-the-links-a-broker-advertises.md)
adds provider shapes and subsumption reports. Behind the `broker` capability (§5.3). An engine without a
client — the offline WASM artifact — knows these operations and answers each with
`component-unavailable` naming `broker`, as it answers a `broker` source or a `publish` option.

| Operation | Body → Result |
|---|---|
| `broker/publish-contracts` | `{ broker, consumer-version, contracts, branch?, tags?, build-url? }` → `{ session, stream }` |
| `broker/publish-provider-shape` | `{ broker, provider-version, provider-shape, branch?, tags?, build-url? }` → `{ session, stream }` |
| `broker/check-contracts` | `{ broker, contracts, provider-version? \| provider-branch?, publish-reports?, components? }` → `{ session, stream }` |

- **The broker descriptor** is what every broker-facing member takes: `url`, `auth` (`bearer` with
  a `token`, or `basic` with a `username` and `password`) and `client`, the HTTP client options the
  HTTP transport's drive role takes (TLS, proxies, timeouts, retries; component-interfaces spec
  [§5.6](../component-interfaces/spec.md#56-the-built-in-http-transports-options), ADR 0035), so one
  configuration reaches the provider and the broker alike. With no `client`, a broker is reached
  through the platform's trust store and the environment's proxies, as today's verifier reaches it.
  A `client` the engine cannot act on fails the operation with `component-failed` naming `broker`,
  carrying `invalid-config` with the member's pointer.
- **Credentials travel in the request and nowhere else.** The engine MUST NOT read broker
  credentials from its environment: a host reads them, by whatever names it supports, and passes
  them. The engine MUST NOT repeat them in an event, a summary, an error or a log. It names the
  broker by its URL with any user information removed, and the lifecycle-hooks spec's redaction
  rules (§7.3) apply to everything it reports.
- **`publish-contracts`** publishes Janus contracts or v1–v4 pacts, all for one consumer, for a
  consumer version, with its branch, tags and build URL; a contract is published as the broker's
  `pact` specification (ADR 0011 decision 6), except that a Janus contract is published as `janus`
  to a broker whose index advertises `pb:publish-janus-contracts`, at that link
  ([ADR 0093](../../decisions/0093-publish-and-fetch-provider-shapes-and-reports-through-the-engines-broker-client-found-by-the-links-a-broker-advertises.md)
  decision 5). The engine reads every document as `verify` reads an
  inline one before it publishes any, so a document that is neither is refused in the response
  (`contract-version-unsupported` or `contract-invalid`, with pointers under `/contracts`), as are
  documents naming two consumers (`malformed-frame`). What it publishes is the document as the host
  sent it, members it does not know included: compact JSON, members in name order, so `$format`
  still comes first. It reaches the network, so it reports on a stream rather than in its result:
  one `broker/published` event per contract, and a terminal `broker/finished` carrying the outcome,
  which ends the broker session (§7.3). The broker accepts or refuses a publication whole, so every
  contract shares its outcome. A refusal, or a broker that cannot be reached, is `failed` with
  `component-failed` naming `broker`, as a fetch that fails is (§8.3).
- **`publish-provider-shape`** publishes one provider shape (design 2.8 §2) for a version of the
  provider it names, with that version's branch, tags and build URL (ADR 0093). The engine reads the
  shape as `subsumption/check` reads one before it publishes it, so a document that is not one is
  refused in the response (`contract-invalid` or `contract-version-unsupported`, with pointers under
  `/provider-shape`). What it publishes is the document as the host sent it, written as a contract
  is. It reports on a stream: a terminal `broker/finished` carrying the outcome, `published` or
  `failed`, which ends the broker session. A broker whose index has no `pb:publish-provider-shape`
  link, which is every broker without the `janus` feature, fails it as `component-failed` naming
  `broker`, carrying `broker-response-invalid`.
- **`check-contracts`** checks Janus contracts or v1–v4 pacts against the shapes their providers
  published to the broker, and returns the reports for the host to decide over with
  `subsumption/decide` (ADR 0093 decisions 1 and 2). Exactly one of `provider-version` and
  `provider-branch` says which shape: the shape published for that provider version, or the latest
  one on that branch. `provider-version` is refused (`malformed-frame`) unless every contract names
  the same provider. The engine reads the contracts before it fetches anything, as
  `publish-contracts` does. It fetches each provider's shape once, runs `subsumption/check` on each
  pair, and emits one `broker/checked` event per contract:
  - `checked`, with the provider version the shape belongs to, the `report` and its `format`, as
    `subsumption/check` answers them;
  - `not-published`, when the broker has no shape there. The host passes the pair to `decide`
    without a report, and `decide` answers it as `provider-shape-missing`;
  - `failed`, with an `error`: the fetch failed, or the pair could not be checked (a fetched shape
    that is not one, or is about another provider, carries `subsumption/check`'s own error).

  The walk compares component operators with the `components` given, as `subsumption/check` does
  ([ADR 0102](../../decisions/0102-a-check-loads-the-components-a-project-declares-and-compares-their-operators-as-their-handshakes-declare.md)).

  With `publish-reports`, each `checked` report is published to the link the shape's own document
  gave for it (`pb:publish-subsumption-report`), with the contract it is about, and the event says
  how in `publication`: `published`, `failed` with an `error`, or `skipped` with a `reason`
  (`not-supported`: the shape gave no link). A publication's outcome never changes the check's.
  The terminal `broker/finished` carries every contract's result and `status`: `checked`, or
  `failed` when any contract failed. A broker whose index has no `pb:provider-shape` link (no
  `pb:latest-branch-provider-shape`, for a branch) does not store shapes: every contract is `failed`
  with `component-failed` naming `broker`, carrying `broker-response-invalid`, never `not-published`,
  which would read as replay-only.
- **The broker resources the client uses** for the two operations above are ADR 0093 decision 3's,
  advertised by the brokers' `janus` feature (staged plan S4.3d). A client finds each by the link the
  broker's index advertises, as it finds `pb:publish-contracts`, never by a path it builds.
  [`examples/broker-shapes.md`](examples/broker-shapes.md) is the worked example.
- **Compression.** A client sends a publication gzipped only when the broker has said it reads
  one (RFC 7694: an `Accept-Encoding` naming `gzip` on a response), and sends it again uncompressed
  if the broker then answers 415. No broker says so today, and the Pact Broker reads a gzipped body
  as JSON and refuses it, so in practice publications go uncompressed (staged plan S1.3).
- **Not defined**: fetching contracts or verification results from a broker for a decision over its
  matrix. That decision is `can-i-deploy`'s, which stays the broker's own and gains subsumption
  reasons from the broker PR series (ADR 0093 decision 9; staged plan S4.3e).

### 8.8 Project configuration — `config/*`

Schema: [`schemas/v1/config.schema.json`](schemas/v1/config.schema.json). Decided by
[ADR 0055](../../decisions/0055-verify-a-provider-in-a-test-through-the-run-with-handlers-as-loopback-hooks.md):
a host that verifies inside a test reads the project's configuration file (lifecycle-hooks spec §6.1)
through the engine's host, so every SDK resolves it exactly as `janus verify --config` does. Behind
the `config-loading` capability (§5.3). An engine without a loader, the offline WASM artifact, knows
the operation and answers it with `component-unavailable` naming `config-loader`.

| Operation | Body → Result |
|---|---|
| `config/load` | `{ path }` → `{ config }` |

- **`load`** runs the loader (lifecycle-hooks spec §7.1) on the file at `path`, in YAML or JSON, and
  answers the resolved document: `version`, `hooks` (`hook-config.schema.json`) and `components`
  (design 2.6 §10.2), with every `${VAR}` interpolated, every script inlined and every path made
  absolute. A host puts `components` in `target.components` and `hooks` in `target.hooks`, and may
  add entries of its own after them, before it sends `verification/verify`.
- **`path` is absolute.** The engine resolves no path against a directory of its own; a relative
  one is `malformed-frame`.
- **The variables are the engine process's environment.** A subprocess engine has the environment
  its host started it with, which is the host's own unless the host chose otherwise.
- **Errors** are the loader's (lifecycle-hooks spec §11): `hook-unresolved` for a file or script
  that cannot be read or an unset variable, with `path` or `variable` in `details`;
  `hook-config-invalid` for a document that does not validate, with its `problems`.
- **The answer carries secrets** back to the host whose environment they came from. The engine
  MUST NOT repeat them in a log: a hook entry's `config` and its `run`'s `headers` and `env` are
  hidden there, as in any frame.
- **Not a run.** A verification run still reads no file and no variable; `verify` receives a
  closed document (ADR 0014). `config/load` is an operation a host chooses to make before it.

### 8.9 A contract as its text

A host that parses a contract and writes it back can change it: a number re-spelled by its
language's parser, an integer above 2^53 rounded. So a contract can cross the boundary as its text,
behind the `contract-text` capability (§5.3, [ADR 0063](../../decisions/0063-carry-a-contract-across-the-engine-boundary-as-its-text-and-pin-how-numbers-are-written.md)).

- **Out.** To a host that declared `contract-text`, `consumer-session/finalise` and `upgrade/pact`
  answer with `contract-text` in place of `contract` (unless `finalise` wrote it, §8.2): the contract's canonical bytes (contract-file
  spec §2.4) as a string, its trailing LF included, present exactly when `contract` would be. The
  host writes the string's UTF-8 encoding and adds and removes nothing. A JSON frame carries it as a
  JSON string and a CBOR frame as a text string, exact under either. A host that did not declare it
  gets `contract`, as before.
- **In.** Wherever a request carries a contract or a v1–v4 pact — the `inline` source's `contracts`
  in `verification/verify`, `upgrade/pact`'s `pact`, `subsumption/check`'s `contract` and
  `broker/publish-contracts`'s `contracts` — it may carry the document's text. The engine reads it as
  it reads a file, whatever its layout. A contract and a pact are always objects, so a string is never
  ambiguous. Text that is not JSON is `contract-invalid`, with a problem at the member that held it.

## 9. Events and streams

Delivery model fixed by [ADR 0005](../../decisions/0005-poll-based-event-delivery.md):
**polling is the baseline on every pipe; push is a negotiated, stdio-only optimisation.**
Schema: [`schemas/v1/events.schema.json`](schemas/v1/events.schema.json).

### 9.1 Streams

A **stream** is an ordered sequence of events produced by work inside one session. v1 defines
two producers, the verification run and the broker session's publication (§8.7).
A consumer session whose `create` asked for `events` is the third (§8.2, staged plan S3.5): its
transports' activity, from `create` until `finalise`.
Stream ids are engine-assigned opaque strings, scoped to their session and handed to the
host in the result of the operation that started the work (`verification/verify`,
`broker/publish-contracts`, `consumer-session/create`). A stream
ends when its final event has been *delivered*; polling an unknown or ended stream is
answered with error `stream-not-found`.

### 9.2 The Event shape

```json
{ "stream": "s-1", "seq": 4, "kind": "verification/interaction-result", "payload": { … }, "last": false }
```

- `seq` (integer): starts at 1, increments by 1, no gaps — the host can detect its own
  bookkeeping errors.
- `kind` (string): open vocabulary, namespaced like operations. A host encountering an
  unknown kind applies policy with the name in hand (skip, log, surface) — it MUST NOT
  fail, and MUST still honour `seq` and `last`.
- `payload` (object): kind-specific document.
- `last` (boolean, default false): **termination is structural.** The final event of a
  stream carries `last: true`, whatever its kind — so completion never depends on
  recognising a vocabulary value. After it, the stream id is invalid, and a session that
  ends with its work (§7.3) is closed.

### 9.3 Ordering and delivery guarantees

Within a stream, events are delivered in `seq` order, exactly once. Across streams there is
no ordering guarantee. The engine buffers undelivered events and MUST NOT drop them; if a
buffer cap is reached it applies backpressure by pausing the producing work until the host
drains (loss is never the pressure valve).

### 9.4 `events/poll`

| Operation | Body → Result |
|---|---|
| `events/poll` | `{ streams, max?, wait-ms? }` → `{ events }` |

Drains up to `max` (default: engine's choice) pending events from the given streams, in
per-stream order. If none are pending and `wait-ms` is positive, the engine MAY hold the
response up to that long (long-poll) and respond as soon as an event arrives; the default is
`0` (return immediately). On the call pipes the pipe is serial, so hosts there SHOULD use
short waits and interleave polls with their other requests; on stdio, long-polls pipeline
freely (§3.2).

### 9.5 Push delivery (`push-events` capability)

When both parties declared `push-events` (§5.3; meaningful on the stdio pipe only), the
engine MAY deliver events as EventFrames (§4.3) instead of holding them for poll. Every
event still arrives exactly once — pushed events are never also returned by `events/poll` —
and all §9.2–9.3 guarantees are unchanged. Hosts implement the poll model regardless and
treat push as a latency upgrade, not a second semantics.

### 9.6 Event kinds (v1)

On the verification stream, but for the broker and consumer-session kinds, each on its own session's
stream; the vocabulary is open and grows without a version bump. No event
repeats a credential: every string found under a member the transport declares as one
(component-interfaces spec §5.8), or that a contract recorded redacted, in the interaction, the
request sent or the reply, is replaced by `[redacted]` wherever it would appear, in a mismatch, a
result's `output`, its transport's `error`, an executed plan or the plan beside it (ADR 0074, ADR 0114). `verification/explain` does the same with its
subject and its `values`.


| Kind | Payload | Notes |
|---|---|---|
| `verification/started` | run description (contract count, provider) | first event |
| `verification/interaction-started` | interaction ref, variant | |
| `verification/interaction-result` | interaction ref, variant, status, mismatches (a slot that could not be decoded is one, at the slot's path, with no `action`; ADR 0101; an absent value is one, its `folded` counting the checks under it that found it absent too, plan-grammar spec §2.4, ADR 0134), or an `error` (`component-failed` naming `content/<type>` and the slot's `path` when the component decoding the reply died); `output`, the lines its transport had to say about the exchange, whatever its status, as plain text with no credential the engine knows of (a pact plugin's, through its bridge; ADR 0114), absent when there are none; and, when it failed, `redacted`, the request's members the contract recorded redacted that no `before-request` hook replaced (ADR 0074) | one per interaction × variant |
| `verification/hook` | hook point, outcome (design 2.7) | hook activity is events, per the RFC |
| `verification/warning` | a `code`, the interaction ref and variant, and what the code needs: `state-resolution-disagreement` (`resolved`, `recorded`), `generator-failed` (`target`, `generator`, `message`; ADR 0034), `state-unhandled` (`state`, `message`; ADR 0058), `content-degraded` (`target`, the slot's path then the component's path inside its document; `content-type`, `degradation` as the component gave it, `message`; ADR 0101), `content-type-differs` (`target`, `declared`, `labelled`, `message`: a contract's declared slot arrived labelled with another type and was decoded as declared; ADR 0101) | before the result it qualifies; a warning never changes a verdict |
| `verification/report` | `text`, a block of whole lines a host prints as it arrives followed by a line break, and `text-segments` for a host that declared `segments` (§2.7) | when `options.report` asks (ADR 0059): after each event worth a line of the run's report (the start, each result with its states, `output`, mismatches and the hook that failed it, warnings, fetches, publications, executed plans), and the summary's line before the terminal event. The layout is the engine's, so every host prints the same report |
| `verification/executed-plan` | the executed plan document/text (design 2.4), and `text-segments` for a host that declared `segments` (§2.7) | emitted when `verify` options request it — this is how `explain --executed` gets its input |
| `verification/fetched` | the broker (its URL, without credentials), and per pact its consumer, `pending`, `wip` and notices | a `broker` or `urls` source, before the first interaction (§8.3); a `urls` source's broker is its first URL's origin |
| `verification/published` | a pact's consumer, the provider version, and the outcome: `published`, `failed` with an `error`, or `skipped` with a `reason` (`filtered`: the run's filter narrowed it; `not-from-a-broker`: a `urls` source's pact no broker served) | one per pact, when `options.publish` asks (§8.3) |
| `verification/finished` | the summary document | carries `last: true`; ends the session |
| `broker/published` | a contract's consumer and provider, and the outcome: `published`, or `failed` with an `error` | one per contract (§8.7) |
| `broker/checked` | a contract's consumer and provider, and the outcome: `checked` with `provider-version`, `report` and `format`; `not-published`; or `failed` with an `error`. With `publish-reports`, a checked contract's `publication`: `published`, `failed` with an `error`, or `skipped` with a `reason` | one per contract of `broker/check-contracts` (§8.7) |
| `broker/finished` | the outcome and the broker (its URL, without credentials). For `publish-contracts`: `status` (`published` or `failed`), the consumer and its version, every contract's result, the broker's `notices` as text, and an `error` when it failed. For `publish-provider-shape`: `status`, the provider and its version, `notices` and `error` likewise. For `check-contracts`: `status` (`checked` or `failed`) and every contract's result, as its `broker/checked` event carried it | carries `last: true`; ends the broker session |
| `consumer-session/exchange` | `transport`, the instance that received the request; `status`: `matched` (answered with its variant's reply), `mismatched` (rejected), `undelivered` (matched, but its reply could not be delivered) or `unmatched` (nothing was armed, so it was refused); and but for `unmatched`, the `handle` and `variant` it went to (§8.2, ADR 0069), with `mismatches` when it did not match or was not delivered, redacted as `report-variant`'s are | one per request a started transport receives, once its outcome is recorded, in a session whose `create` asked for `events` (staged plan S3.5). A host that reads them says what each was while the test runs, so the engine logs its own account of each only at `debug` |
| `consumer-session/finished` | `{}` | carries `last: true`; `finalise` appends it, and an exchange still waiting for room in the stream is released, its event dropped, since `finalise` waits on no host |

The summary document the terminal event carries is the document a report is written from, so it
names **who the run was about**: `consumers` and `providers`, positionally parallel, one entry per
source document, plus `failures` naming the pair each failing variant belonged to. That is what
makes a run attributable per pair by `subsumption/decide` (§8.6) — a summary that said "verified"
without saying which consumer and which provider it verified could not be read back as an answer
about either. Positionally parallel too, `pairs` gives each source document's own part of the run
([ADR 0033](../../decisions/0033-count-a-runs-variants-per-source-document-in-its-summary.md)):
its `consumer` and `provider`, its `status` (`failed`; `incomplete` when the run stopped before
finishing it; `filtered` when the run's filter excluded any of its recorded variants; otherwise
`verified`) and its own `variants`, which the run-level `variants` adds up. A
pending source that failed is `failed` there; whether that fails the run is the run's `status`.

The run's own `status` is `failed` when a variant that is not pending failed or a hook aborted the
run, `filtered` when its filter excluded at least one recorded variant (§8.3), and `verified`
otherwise. `filtered` is not a pass: it says what was replayed passed, and that not everything was
(variant-semantics spec §5.1). The summary's `filtered` member says the same as a boolean, and so
does `verification/started`'s. A
run from a `broker` source also says, positionally beside `consumers`, which
sources were `pending`, so a reader can tell a pending pact's failures from the ones that fail the
run, and, when it published, a `publication` entry per pact (§8.3). A run that declared components lists
each one it loaded as `components`, as a contract's `metadata.components` does (contract-file spec
§3.2, [ADR 0097](../../decisions/0097-record-each-declared-component-a-session-or-run-loaded-by-the-digest-a-declaration-would-pin.md)),
so a reader can tell which bytes decoded the provider's bodies. A run that `stop-on-first-failure`
ended says `stopped: "first-failure"`; its `variants` count what it reached, and `variants.not-run`
the recorded variants it did not reach, which no other tally counts. A run a hook aborted carries
`not-run` too.

A run always ends its stream. One the engine cannot complete — a bug stopped it part way — still
emits `verification/finished`, with `status: failed` and an `error` member holding an `EngineError`
of code `internal` (§10.1); what it had tallied is lost, so `variants` and `failures` may be absent.
A host can therefore poll until the terminal event with no timeout of its own: an empty poll means
nothing happened within `wait-ms`, never that the run is gone.

## 10. Error taxonomy

Schema: [`schemas/v1/engine-error.schema.json`](schemas/v1/engine-error.schema.json).

### 10.1 Errors are values

Every failure crosses the pipe as an `EngineError` in a ResponseFrame — never a panic, trap,
exception or broken pipe. The engine's dispatch boundary MUST catch panics and convert them
to code `internal` (with enough detail for a bug report; a panic reaching the pipe is itself
a bug). An `EngineError` carries:

- `code` (string, required): machine-readable, kebab-case, open vocabulary.
- `category` (string): coarse classification enabling sane handling of *unknown* codes —
  the category fallback. Open vocabulary; v1 defines the five below.
- `message` (string, required): human-readable; never dispatch on it.
- `details` (object): code-specific structure, specified with each code.
- `chain` (array): its layers, outermost first, each `{ code?, message }` in that layer's own words
  only ([ADR 0054](../../decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md)).
  The first is the error itself and the last its root cause. `message` keeps its meaning, the
  complete sentence, normally the layers joined with `: `, so a host that reads only `message` loses
  nothing. A layer that only names a library in the way is left out by whoever writes the chain.
  Absent when the error has no cause worth a layer.

A host that shows a chain SHOULD lead with its innermost layer that has a `code`, the most
specific thing that failed and the part a user can look up, then say the root cause when that is
another layer, and offer every layer on request. `component-failed`'s own layer (§10.2) only says
that a component failed, so it is rarely the one to lead with. The same member, under the same
rules, is on every error that has the protocol's shape: a component's (component-interfaces spec
§11.1) and a hook's (lifecycle-hooks spec).

### 10.2 Categories and codes (v1)

| Category | Meaning / host fallback for unknown codes in it | v1 codes |
|---|---|---|
| `protocol` | the host is using the pipe wrongly — an SDK/embedding bug; fail the run, report as integration error | `malformed-frame`, `handshake-required`, `protocol-version-unsupported`, `operation-unsupported`, `capability-required`, `engine-shut-down` |
| `session` | a stale or wrong identifier; fail the operation, report as SDK/user error | `session-not-found`, `handle-not-found`, `variant-not-found`, `filter-matches-nothing`, `stream-not-found` |
| `document` | a document the *user* authored is invalid; surface with positions | `interaction-invalid`, `contract-invalid`, `contract-version-unsupported`, `document-mismatched`, `variant-budget-exceeded`, `pacts-not-found`, `contract-conflict` |
| `component` | a component (transport, content handler, matcher, hook — built-in or third-party) is missing or failed | `component-unavailable`, `component-failed` |
| `internal` | an engine bug; report upstream | `internal` |

`document-mismatched` is the answer when two documents are each valid but not about the same
thing — a consumer contract handed to `subsumption/check` with another provider's shape (§8.6).
It carries `{ member, contract, provider-shape }`. Refused rather than answered, because the
answer would be a report in which nothing matched, and that reads like "this provider publishes
nothing" instead of "you passed the wrong file". An operation that reads *two* documents of
different kinds names the member rather than an index: `subsumption/check`'s document errors carry
`member` (`"contract"` or `"provider-shape"`) beside the usual `problems`, because "contract 0 is
invalid" would send a reader to the wrong file.

`details` conventions worth fixing now: `protocol-version-unsupported` carries
`supported: [int]`; `operation-unsupported` carries `op`; `capability-required` carries
`capability`; `interaction-invalid` and `contract-invalid` carry `problems: [{pointer, message}]`,
`pointer` an RFC 6901 JSON pointer (positions a DSL can surface — matches contract-file spec
§11's finding-pointer convention); `component-unavailable` and `component-failed` carry
`component` (the component's identifier/requirement, e.g. `content/protobuf >= 2`) and, for
failures, `error` — the component's own error document, passed through opaquely: the kernel
does not understand component error interiors and MUST NOT translate them (design 2.6 owns
their shape).

`contract-conflict` is a contract file that `finalise`'s `write` cannot merge into (§8.2): it carries
`path`, and `interactions: [{ description, states? }]` naming each interaction recorded differently,
or `consumer` and `provider` when the file is another pair's.

`pacts-not-found` is a `broker` source whose selectors selected nothing (§8.3): the selectors are
the user's, so it is theirs to fix. A broker that cannot be reached, refuses the credentials or
answers something the client cannot read is `component-failed` naming `broker`, with the client's
own error document (`broker-unreachable`, `broker-refused`, `broker-response-invalid`) as `error`.

A host encountering an unknown `code` applies its category's fallback; unknown `category`
(or none) is treated as `internal`. Test-outcome information — mismatches, verification
failures — is **not** an error: a verification that ran and found mismatches is a
*successful operation* whose results report failures (§8.2 `finalise`, §9.6 events). Errors
mean the machinery could not do its job.

## 11. Compatibility policy

### 11.1 The promise

An SDK pinned to protocol version N can expect any engine that negotiates N — including
every engine release k versions later — to speak N as specified here, verbatim: every v-N
operation, event kind and error code keeps its specified semantics, and everything the
engine has grown since arrives only through the open-world mechanisms below. Symmetrically,
an engine can expect a host that negotiated N to tolerate vocabulary growth per §2.2. The
protocol version bumps only for changes the rules below cannot absorb, and a bump is a
design failure to be argued for, not a release habit.

### 11.2 What may change within a version

Allowed (additive, no bump):

- new operations, event kinds, error codes/categories, capability names, `x-known-values`
  entries — vocabulary growth is the designed-for common case;
- new *optional* members anywhere, including result documents (old readers ignore and
  preserve them, §2.2 rule 2);
- new optional members in request bodies, provided the engine's behaviour without them is
  the previous behaviour (defaults preserve old semantics);
- **new representation tag values** on a tagged member (§2.5) — the tag is an open vocabulary
  like any other, and a reader that does not know a value surfaces it by name (§2.2 rule 3);
- **new frame encodings** (§3.4): an encoding is a way of writing the same document, so it
  changes no schema and no semantics. It arrives as a name in the `encoding` capability's
  vocabulary, is used only when both parties chose it, and JSON stays mandatory — a host that
  never heard of it is unaffected.

Never within a version:

- removing or renaming a member, operation, event kind or error code (deprecate instead:
  mark `deprecated: true` in the schema, keep the semantics);
- changing a member's type or narrowing its value space;
- **changing a member between text and bytes** — adding or removing `contentEncoding`, or
  adding or removing `x-tagged-by` (§2.4–2.5). It is a type change in any encoding with a
  native byte-string type, and in JSON it silently reinterprets bytes already on the wire,
  which is worse than breaking loudly;
- **changing what a representation tag means**, or dropping one from a tag vocabulary (§2.5) —
  the tag values are how a reader decides whether to decode at all, so a redefinition is a
  silent misread rather than a caught error; `base64` in particular is fixed protocol-wide;
- making an optional request member required, or otherwise changing what an existing
  well-formed frame means;
- closing anything: introducing `enum`, `additionalProperties: false`, or shrinking
  `x-known-values`;
- changing the frame envelope's required member set (§2.2 rule 4).

### 11.3 Unknown-value policy (summary)

| Situation | Reader | Required behaviour |
|---|---|---|
| unknown `op` | engine | error `operation-unsupported`, op named |
| unknown frame `type` | either | §4.5 — ignore (stdio) / `malformed-frame` (call pipes) |
| unknown event `kind` | host | policy with the name in hand; honour `seq`/`last` (§9.2) |
| unknown error `code` | host | category fallback (§10.2) |
| unknown representation tag | either | surface by name; neither decode it nor assume text (§2.5) |
| unknown capability name | either | ignore (§5.3) |
| unknown encoding name | engine | do not select it; fall back to JSON (§3.4) — negotiation cannot fail |
| unknown object member | either | ignore, preserve where practical (§2.2) |

The shared property: **every unknown arrives named** (spike 1.1, finding 10) — degradation
is a policy decision made with the unknown's identity in hand, never an accident.

### 11.4 The schema-compatibility checker

The rules in §2.2 and §11.2 are enforced by a checker in CI, run on every change to
`schemas/`: it lints each schema against the authoring rules (open vocabularies, no closing
keywords, titles, no remote `$ref`, well-formed bytes markers and tag vocabularies) and diffs
each schema against its version on the base branch, failing the build on any change §11.2
forbids — including the text/bytes flip and a shrinking tag vocabulary, which no JSON Schema
validator would catch: `contentEncoding` is annotation-only and `x-tagged-by` is ours.
Governance does the job the type system no longer does (ADR 0002); a schema change that fails
the checker is either a mistake or a deliberate new protocol version, and the checker forces
that choice to be explicit.

The checker is [`tools/schema-compat`](../../../tools/schema-compat/README.md) (built, not
adopted — the README records why no existing differ fits); CI runs `lint` on every build and
`diff` against the base branch on every pull request.
