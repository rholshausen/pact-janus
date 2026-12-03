---
engine: minor
---

# A Janus contract can have protobuf bodies, read with the descriptors the consumer recorded

A release now carries `janus-protobuf.wasm`, the protobuf content component (ADR 0123). It is listed in
`SHA256SUMS` and attested like every other file. A project declares it in its `components` as a `file`
source with that digest. It reads `application/protobuf`, `application/x-protobuf` and
`application/vnd.google.protobuf`, and the content type's `message` parameter names the message:
`application/protobuf; message=.acme.Order`. It compiles the `.proto` files under the directories its `fs`
grant names. A message decodes to the proto3 JSON mapping, with three differences: fields keep their
`.proto` names, a field with presence is a member only when it is set, and 64-bit integers are numbers.

`content/compile` may now answer `schemas`. A contract records each one once in a new top-level
`content-schemas` member, keyed by the SHA-256 of its octets, and the interaction lists those digests
in its own `content-schemas`. Every later `decode`, `encode`, `compile` and `label` call for that
interaction's slots carries them as `schemas`. A verifier therefore reads a provider's protobuf with the
consumer's descriptors and needs no `.proto` files. A digest with no value, or a value that does not
match its digest, is `contract-invalid`. A contract with no such content is written as before.

A relative `fs` grant path in a project's configuration is now resolved against the configuration file,
as a `file` source's path already is. Before, it was relative to wherever the run started.

`janus derive <file.proto> --provider <name> --message <name>... [--import-path <dir>]...` writes a
message producer's shape with one entry per named message, each selected by its metadata's
`contentType`. Its body is the shape of the document the component decodes the message to. It reports
the losses `cardinality-unstated`, `cardinality-assumed`, `oneof-unexclusive` and `recursion-cut`. An
import is found under each `--import-path` (`-I`) and then the file's own directory. The option is named
for any format that imports others, but only a `.proto` file reads it today; given with an OpenAPI or
AsyncAPI document, it is a usage error.
