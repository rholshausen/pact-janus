---
engine: patch
---

# A frame too deep to read is answered under its own id

A request nested deeper than the engine reads JSON (128 levels) is answered with `malformed-frame` under the request's `id`,
where the `id` was empty. An empty one now means the `id` could not be read either, and an SDK must still not leave a
request waiting on it (engine-protocol spec §4.4): the conformance case `live/document-too-deep-to-read` holds an SDK to
that.
