# 0123 — A protobuf body is read by a declared component, with the descriptors the consumer's contract records

- **Status**: accepted
- **Date**: 2026-12-03
- **Plan tasks**: S5.12 (a native protobuf content component, and `janus derive` from a `.proto`); S4.2's
  protobuf half (ADR 0088 decision 8, moved by ADR 0106)
- **Evidence**: component-interfaces spec §3.3, §6, §6.4, §9.2 and §10.4; contract-file spec §5.5 and
  §7.1; [ADR 0106](0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md)
  (a plugin cannot decode, so S4.2's protobuf half is not the bridge's);
  [ADR 0088](0088-derive-a-provider-shape-from-openapi-with-janus-derive-and-report-every-mapping-that-loses-something.md)
  and [ADR 0091](0091-derive-a-message-producers-shape-from-asyncapi-selected-by-the-values-its-messages-fix.md)
  (what `janus derive` writes and reports); `corpora/verifier/plugins/protobuf-message`, pact-plugins'
  protobuf example as pact-jvm wrote it, whose pact carries the descriptors it was written with;
  `engine/kernel/src/protocol/scope.rs` and `contributions.rs`, which ask `content/compile` of every
  declared slot at `add-interaction` and at verification

## Context

A Janus contract cannot have a protobuf body today. The only way to verify protobuf is the bridge
(S5.2), which hands a pact's body to today's protobuf plugin, and a plugin compares bodies without
decoding them. No document comes out for a shape to describe, so `janus derive` cannot write a shape
from a `.proto`, and `janus check` has nothing to compare (ADR 0106).

Protobuf differs from the content types the engine reads now in one way that matters. The octets do
not carry the names. A field is a number on the wire, and its name and type live only in the
descriptors compiled from a `.proto`. So the question is not only how to decode, but **whose
descriptors**. The consumer's mock encodes its document with the consumer's `.proto`. A provider builds
its messages from its own. The two can disagree:

- **A field renamed and kept at its number** is wire-compatible: the consumer reads the provider's
  message as before. Decoded with the provider's descriptors, it fails a shape written in the old name.
- **A field moved to another number and kept at its name** is a break: the consumer reads nothing where
  it read the field before. Decoded with the provider's descriptors, it passes.

Read with the provider's descriptors, a verification would fail on a change that breaks nothing, and
pass on one that breaks the consumer. Today's protobuf plugin avoids both, because a pact records the
consumer's descriptors (`pluginConfiguration.protobuf.descriptorKey`) and the plugin decodes the
provider's octets with them. Contract-file spec §5.5 already reasons the same way about a declared type:
a verifier decodes a reply under the type the consumer declared, "the consumer's shape is about the
document as the consumer declared it". Descriptors are part of that declaration.

The component interfaces give a content component two things to read from: the slot's content type
with its parameters, and its grants (§10.4). Every WASM call is a new instance with a new handshake
(§3.4), so nothing carries over from one call to the next. A contract has no place for what a component
read from its grants.

## Decision

1. **Protobuf is a declared WASM component, `protobuf`, that this repository builds and releases.**
   - It lives in `components/protobuf/`, a workspace member. The directory holds components the
     project ships that are not built in. The crate is a `cdylib` exporting the pipe world for
     `wasm32-wasip2`, and an `rlib` that `janus derive` links, so the shape it derives describes exactly
     the document the component decodes.
   - It is not a built-in. A built-in has no grants, so it would have nowhere to read a `.proto` from.
     The component interfaces have been generally available since ADR 0104, so a project declares it
     like any other component, and it proves that content components are not JSON-shaped.
   - It is released with the engine, at the engine's version (as the bridge is, ADR 0112), as the
     asset `janus-protobuf.wasm`, in `SHA256SUMS` and attested. A project declares it as a `file` source
     with its digest. Publishing it to an OCI registry, signed, is S5.16.
   - Its handshake declares `content` and no matcher. It contributes three `content-types`:
     `application/protobuf`, `application/x-protobuf` and `application/vnd.google.protobuf`. It has
     no actions, operators or substitutions: every value operator already means the same thing in the
     document it decodes.
2. **A content type names its message, and a grant supplies the `.proto` files.**
   - The message is the content type's `message` parameter, fully qualified, with or without a
     leading dot: `application/protobuf; message=.io.pact.plugin.InitPluginRequest`, as today's plugin
     writes it. A protobuf type with no `message` cannot be decoded, and the error says so.
   - Each directory in the component's `fs` grant is an import root. The component compiles every
     `.proto` file under its roots inside the component, with `protox`. The well-known types are built
     in. A file that does not compile fails every call with the compiler's message and the file's path.
     A message found in no file fails as an unknown message.
   - Compiling on every call is the cost of having no state between calls. If a pilot finds that
     cost too high, the component can accept a compiled descriptor set from its roots instead (see the
     tripwire).
3. **The decoded document follows the proto3 JSON mapping, with three exceptions that keep it exact.**
   - A message is an object with a member per field, named as the `.proto` names it, in declaration
     order. The proto3 JSON mapping's lowerCamelCase `json_name` is not used, because today's plugin's
     paths use the `.proto` names, and so does the author of a `.proto`.
   - **Presence follows the wire.** A field with no presence (a proto3 scalar, enum, `repeated` or
     `map` field) is always a member, holding its default when the wire omits it, because the wire
     cannot tell "absent" from "default". A field with presence (a message field, proto3 `optional`,
     proto2 `optional`, a `oneof` member) is a member only when it is set. The handshake declares this
     as the degradation `presence-implicit`.
   - **Exact where the JSON mapping is lossy.** A 64-bit integer is a number, not a string, and a
     `float` is written at its own shortest precision. The JSON mapping stringifies or approximates both
     only because JSON text cannot carry them, and the document model can. `bytes` is base64 text, as
     the JSON mapping has it: the pipe carries the document model's bytes only as a whole slot's value
     (§4), so a `bytes` field inside a message has no other form to cross it in. *(Amended while
     building it: the draft had `bytes` as the document model's bytes.)*
   - An enum is its value's name, or its number when the descriptors name none. A `map` is an object
     keyed by the key's text. A `repeated` field is an array. Non-finite floats are `"NaN"`,
     `"Infinity"` and `"-Infinity"`. A well-known type takes its JSON mapping: `Timestamp` and
     `Duration` as text, wrappers as their value, `Struct`, `Value` and `ListValue` as the values they
     hold, `Any` as an object with `@type`, `Empty` as `{}` and `FieldMask` as text.
   - Unknown fields are dropped. A decode that dropped any reports the degradation `unknown-fields`,
     which a verification shows as a warning (ADR 0101).
   - `encode` is the inverse. A member that names no field fails with its path. It writes a map's
     entries in key order, so the same document is the same octets every time. A missing member is
     the field's default, and a field with no presence that holds its default is not written.
     `decode(encode(d))` equals `d` for every document `decode` produces (§6.2).
   - `compile` refuses a shape that the message cannot carry: an unknown message, and an `object`
     member naming no field, at its path, through the members of `optional`, `nullable`, `each-like`,
     `each-entry` and `one-of`. This turns a misspelt field into an `add-interaction` error, instead
     of a mock's failed encode.
4. **A contract records the descriptors a slot was declared with, and every later call reads the slot
   with them.**
   - `content/compile` may now answer `schemas`: an array of octet values that the component needs in
     order to read the slot as the interaction declares it. The protobuf component answers the
     descriptor set of the message's file and its imports, without source info, so a comment does not
     change it. The engine already asks `compile` of every declared slot at `add-interaction` (ADR
     0100). It now keeps what comes back.
   - The interaction lists the schemas' digests in a new member, `content-schemas`. Each digest is
     `sha256:` and the lower-case hex SHA-256 of the octets. The contract keeps each schema once, in a
     new top-level `content-schemas` map from digest to value. This is the arrangement
     `plugin-configurations` already uses (contract-file spec §7.1):
     - A digest with no value, or a value that does not match its digest, is `contract-invalid`.
     - Merging keeps both contracts' entries.
     - An entry that no interaction names is not written.
     - A change of schema changes the interaction.
   - Every later `content/decode`, `encode`, `compile` and `label` call for one of the interaction's
     slots carries `schemas` with the values it names. That covers a mock's reply, a verifier's
     request and reply, and an embedded part's body. A component given `schemas` reads with them and
     not with its grants.
   - So a provider's verifier reads the provider's octets with the consumer's descriptors, and needs
     no `.proto` files and no `fs` grant: the contract carries what the consumer compiled. A rename at
     the same number passes, and a renumbering fails, as they do with today's plugin.
   - `schemas` is open to any content component. Avro (S6.9) needs exactly this, because Avro octets
     cannot be read without the schema they were written with. A component that answers none records
     nothing, so every contract written before this ADR reads the same way.
   - The engine hands schemas over in the form the contract stores them, base64 octets in the order
     of their digests, in the consumer's session as in a verification, so a component sees one form.
     A component given `schemas` answers none of its own: they are already recorded.
   - A relative `fs` grant is resolved against the configuration file, as a `file` source's path is
     (ADR 0108 decision 2's reasoning), so `grants: { fs: [ { path: protos } ] }` names the same
     directory from wherever a run starts.
   - A slot nothing declares, such as an arrival labelled protobuf with no declared type, has no
     `compile`, so it is read with the grant. So is an embedded part's body, since `compile` is not
     asked for embedded types (S5.8). The record that the contract writes (ADR 0097) names the component
     by digest, as before.
5. **`janus derive` reads a `.proto` into a message producer's shape.**
   - The command line is `janus derive <file.proto> --message <name>... [--import-path <dir>]...`
     (`-I`). The file is compiled as the component compiles it, with each `--import-path` and then its
     own directory as import roots. The option is named for what it does, not for protobuf, so a format
     whose documents import others (Avro IDL, an OpenAPI document's external references) reads it too
     when `janus derive` follows its imports; until then it is a usage error with any other document.
   - `--message` is required. A `.proto` says what messages exist, not which ones the application
     sends, and an entry for a message the provider never sends would claim to admit what it never
     produces. AsyncAPI says what is sent (ADR 0091). A `.proto` does not, so the person running the
     command does.
   - Each named message is an entry of kind `message`, written as ADR 0091 writes one. Its selector is
     the metadata's `contentType`, compared as `http:media-type` with the message's
     `application/protobuf; message=.<name>`, which is what pact-jvm's protobuf messages carry. Its
     `source` names the file and the message. Its body's shape is the message's, from the mapping in
     decision 3. A provider shape declares no content types, so the body's type is the consumer's to
     declare:
     - a field with no presence is a required member, and one with presence is `optional`;
     - integers are `integer`, floats are `decimal`, and strings and `bytes` are `string`;
     - an enum is an `any-of` of its names, or `equality` when it has one;
     - `repeated` is `each-like` with `min: 0`, and `map` is `each-entry`;
     - a well-known type is its JSON form's shape.
   - The losses are reported by code, as S4.2's are:
     - `cardinality-unstated` for every `repeated` and `map` field, or `cardinality-assumed` where
       `--assume-non-empty` writes it as never empty;
     - `oneof-unexclusive` for each `oneof`, whose members are each optional because a shape cannot
       say "at most one of";
     - `recursion-cut` where a message contains itself, and its recursive field is `any` from there.

     *(Amended while building it: the draft declared the body's type in the entry, which a provider
     shape has no member for, and reported `bytes-unstated`, which base64 text no longer needs.)*
   - An AsyncAPI payload in protobuf stays `schema-format-unread`. AsyncAPI has no settled way to say
     which message in a `.proto` a payload is.
6. **The exit is checked end to end.** `components/protobuf/tests/fixtures` holds pact-plugins'
   `plugin.proto` (MIT), the file that compiled the descriptors the `protobuf-message` fixture's pact
   carries. A test does the following, with the component built for WASM:
   - It records a contract in a consumer session for both of that fixture's messages (`InitPluginRequest`
     and `InteractionResponse`), each body declared with its type and its descriptors recorded.
   - It verifies that contract with `janus verify` against the fixture's provider, which passes, and
     against its `-mismatch` provider, which fails at the field.
   - It runs `janus derive plugin.proto` with both messages, and `janus check` of the contract against
     the result.

   The component's own conformance cases (`components/protobuf/conformance/`) pin decode, encode,
   compile and the handshake through the WASM binding, run with `janus component check`.

## Alternatives considered

- **Read the provider's octets with the provider's own `.proto`.** It needs no change to the contract or
  the interfaces. But it fails a wire-compatible rename and passes a wire-breaking renumbering, which
  inverts the one property a protobuf contract test exists for. It would also do worse than the bridge
  that protobuf users have today.
- **Carry the descriptors in the content type, as a parameter.** It needs no new member. But it puts
  kilobytes of base64 into a string that is logged, printed and repeated in every recorded variant.
- **Make the component a built-in, with descriptors only from the contract.** No declaration would be
  needed. But the consumer still has to compile a `.proto` somewhere, and a built-in has no grant to
  read one from. The WASM engine would also carry `protox` for nothing.
- **Use the proto3 JSON mapping unchanged.** Its `json_name`s, stringified 64-bit integers and base64
  bytes are compromises for JSON text. The document model carries all three exactly, and today's
  plugin's paths use the `.proto` names.
- **Omit a field without presence when it holds its default.** A consumer could then write an
  `optional` scalar that the wire cannot express: a mock would serve the default either way, and the
  absent variant would be served as the present one.
- **Derive an HTTP API from `google.api.http` annotations.** It is a real convention, but nothing in
  the corpus or the pilots uses protobuf over HTTP, and the exit is a message producer. The tripwire
  names it.
- **Have `janus upgrade` write a protobuf pact in this component's form in place of the bridge's.** The
  pact carries everything it would need. But the bridge verifies a pact exactly as today's verifier
  does, and a conversion would change its verdicts wherever the plugin's rule semantics differ from
  the shapes'. The tripwire names this too.

## Consequences

- **Exit:** a Janus contract with protobuf bodies verifies against the protobuf example's provider, and
  `janus derive` writes the shape that checks it (decision 6).
- Specification changes:
  - component-interfaces spec §6 gains `compile`'s `schemas` answer and the `schemas` member of each
    content request, and §6.1 describes the protobuf component's document beside the built-ins';
  - `content.schema.json` changes to match;
  - contract-file spec gains a §5.7 for `content-schemas` (both members), and its schema changes to
    match;
  - subsumption-check and plan grammar are unchanged.
- The kernel keeps `compile`'s answer at `add-interaction`, writes it into the contract, reads and
  checks it, merges it (S2.11), and passes each interaction's schemas to every content call for its
  slots, embedded ones included. `Compile`, `Decode`, `Encode` and `Label` each gain a `schemas`
  field, and `wire::PipeClient` forwards it.
- A contract gains a member, and `content/compile` an answer, so this needs an `engine` change file,
  which also covers the new release asset and `janus derive`'s `.proto` input.
- The workspace gains `protox`, `prost`, `prost-reflect` and `wit-bindgen`, and the standalone lockfiles
  are refreshed. `release.yml` builds and attests `janus-protobuf.wasm`. AGENTS.md's layout gains
  `components/`.
- `janus check` compares names, as it does for every shape. A provider that renamed a field at the same
  number is reported by a check against its derived shape, even though its verification passes. The
  check reads the provider's `.proto` and the verification reads the consumer's descriptors, which is
  the honest reading of each document.
- **Tripwires:**
  - compiling the roots on every call shows in a verification's time: accept a descriptor set from the
    roots, which `protoc --descriptor_set_out` writes;
  - a pilot's protobuf is Confluent-framed (a magic byte and schema id before the message): that is a
    content type of its own, and a component of its own;
  - a pilot needs protobuf over HTTP derived: read `google.api.http`;
  - a pilot asks `janus upgrade` for a native protobuf contract: decide it then, against the bridge's
    verdicts.
