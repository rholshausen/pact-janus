---
engine: major
---

# A v4 message is held to its contents' type as metadata, as today's verifier holds it

`janus verify` passed an asynchronous message of a v4 pact that today's verifier fails, and now fails it: one
answered with no `Content-Type`, JSON included, when the pact's contents name a type its metadata does not
(`Expected '' to equal 'application/json'`). A type that is spelled otherwise, `application/xml` for
`text/xml`, fails too. Send the `Content-Type` the pact names.

A message producer in an SDK's test that gives no type is still held to its contents alone. One that gives a
type is compared as written.

A contract is verified as before, and passes an unlabelled message whose contents are detected as its type.
`janus upgrade`, and the SDKs' Pact-compatible APIs, now write a synchronous message's `contentType` pattern to
admit an empty type as well, which its pact admits. A test that adds such a message to a contract file recorded
before is refused as `contract-conflict`: delete the file, and record it again. A metadata rule on a
`contentType` the metadata does not name is reported as `rule-unmapped`.
