---
engine: patch
---

# The conformance suite has a case for a multipart message

`live/multipart-message` records a message whose body is `multipart/form-data`, written with `content`
over the multipart component's document, and pins the bytes the test is handed and the contract the
engine writes. Every SDK runs it, and must pass it to stay conformant against this engine.
`janus-spec.tar.gz` carries the new case.
