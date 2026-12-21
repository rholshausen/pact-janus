---
engine: major
---

# A pact's reply with no `Content-Type`, or with no body, is judged as today's verifier judges it

`janus verify` passed two kinds of reply to a v1–v4 pact that today's verifier fails, and now fails them:

- **A reply with no `Content-Type`**, to a pact that names its body's type and no header, is held to the type
  its content is detected as: JSON, XML, HTML, or else `text/plain`. So an unlabelled CSV, form, YAML or
  binary reply fails, with `Expected a body of 'text/csv' but the actual content type was 'text/plain'`. Send
  the `Content-Type`.
- **An empty reply** to a text or binary body with a rule on the whole body, a `type` rule or a pattern like
  `.*`, fails: there is no body to apply the rule to.

It also passes two that it failed: a reply labelled `application/xml` for a `text/xml` body, or the reverse,
and one whose type differs from the pact's in its `+suffix` alone.

`janus upgrade`, and the SDKs' Pact-compatible APIs, write the same into a contract. The `content-type` they
add for a pact that names none is required, not `optional`, when the body's type could not be detected, so a
mock always serves it. A `type` rule on a whole text or binary body is `not-empty`. A new finding,
`empty-body-admitted`, reports a pattern that admits an empty body.

A contract these write for a pact that names no `Content-Type` is not the one an older engine wrote, since the
pattern on the header changed too. A test that adds to a contract file recorded before is refused as
`contract-conflict`: delete the file, and record it again.
