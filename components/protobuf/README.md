# protobuf

The protobuf content component ([ADR 0123](../../Documentation/decisions/0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md)).
It reads a protobuf message into a document a shape can describe, and writes one back. It is a declared
WASM component, not a built-in, because it reads `.proto` files from the directories a project grants it.
Each engine release carries it as `janus-protobuf.wasm`.

## Declaring it

A consumer grants it the directories its `.proto` files are in. A relative path is resolved against the
configuration file:

```yaml
components:
  - name: protobuf
    source:
      kind: file
      reference: janus-protobuf.wasm
      digest: sha256:…   # from the release's SHA256SUMS
    grants:
      fs:
        - path: protos
          access: read
```

A body declared as `application/protobuf; message=.acme.Order` is then read as the message `acme.Order`.
`application/x-protobuf` and `application/vnd.google.protobuf` work too.

`content/compile` answers the descriptors of the message's file and its imports, and the contract records
them in `content-schemas`. A provider's verifier declares the component with no grant, and reads the
provider's octets with the consumer's descriptors. So a field renamed at its number passes, and a field
moved to another number fails, as with today's protobuf plugin.

## The document

The document is the proto3 JSON mapping, with these differences:

- a member per field, named as the `.proto` names it, in declaration order;
- a field with no presence is always a member, holding its default when the wire omits it. A field with
  presence (a message, `optional` or `oneof` field) is a member only when it is set;
- 64-bit integers are numbers, a `float` is written at its own shortest precision, and `bytes` is base64;
- an enum is its value's name, a `map` an object in key order, and a well-known type its JSON mapping.

A field the descriptors do not name is dropped, and the decode reports the `unknown-fields` degradation.

## Deriving a shape

`janus derive orders.proto --provider orders --message acme.OrderPlaced` writes a message producer's
shape from this crate's own mapping ([`src/shape.rs`](src/shape.rs)), so the shape describes the document
the component decodes.

## Building and testing

```bash
cargo build --release -p pact_janus_component_protobuf --target wasm32-wasip2
cargo test -p pact_janus_component_protobuf
janus component check target/wasm32-wasip2/release/pact_janus_component_protobuf.wasm components/protobuf/conformance
```

`cli/tests/protobuf.rs` builds it for WASM and runs the end-to-end exit: a consumer records a contract,
`janus verify` checks it against `corpora/verifier/plugins/protobuf-message`'s provider, and `janus derive`
writes the shape that `janus check` reads. `tests/fixtures/README.md` gives the fixtures' provenance.
