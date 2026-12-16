---
engine: minor
---

# `with_binary_body` can type a message's body without its metadata `contentType`

In `consumer-session/add-pact-interaction`, `with_binary_body` with `content_type_header: false` on a
message now types the body without writing its type into the message's metadata as `contentType`, as it
already types an HTTP body without a `Content-Type` header (ADR 0130). The default is unchanged, so a
library that does not send the argument records what it did.

The conformance suite has a new facade case, `facade/pact-rust-messages`, with a Rust subject. An SDK not
written in Rust runs the same cases as before. `janus-spec.tar.gz` carries the new files.
