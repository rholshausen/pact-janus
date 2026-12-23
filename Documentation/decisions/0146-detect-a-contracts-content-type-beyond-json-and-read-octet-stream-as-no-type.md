# 0146 — Detect a contract's content type beyond JSON, and read `application/octet-stream` as no type

- **Status**: accepted; amends [ADR 0049](0049-match-a-content-type-against-the-arrivals-own-octets-and-labels.md)
  decisions 1 and 2 (what counts as a declared or labelled type, and who detects one), and its tripwire
- **Date**: 2026-12-23
- **Plan tasks**: S1.50; found by S1.49
- **Evidence**: the 41 upgraded interactions S1.1's harness found to have another verdict than their pact, in
  `matching-rules/content-type-on-json-values`, `bodies/type-rules-on-text-and-octets` and
  `messages/type-rules-on-metadata`; RFC 2046 §4.5.1; RFC 9110 §8.3; RFC 7303 §9.2; component-interfaces spec §6.5

## Context

A `content-type` shape admits octets of a type. ADR 0049 has it read the type the content is declared as, or
labelled as, and detect one only when there is neither. Two things made that weaker than it sounds:

- **Only the JSON component detected anything.** A shape of `image/png` passed only octets labelled so. A PNG in an
  unlabelled multipart part, or in a JSON document as base64, had no type.
- **`application/octet-stream` counted as a type.** RFC 2046 gives it to octets nobody knows the type of, and RFC
  9110 lets a recipient examine content so labelled. It is also what a file upload is labelled when the client
  does not know better, so it is the label a `contentType` rule is most often written against.

So `janus upgrade` could turn a pact that passes into a contract that fails the pact's own example.

## Decision

1. **`application/octet-stream` says no type**, declared or labelled, on a slot or on a part, unless it is the type
   the shape asks for. The next source answers: the label after the declaration, detection after the label. When
   nothing is detected, the message still says `application/octet-stream`.
2. **Every type with a signature is detected**, each by the component it belongs to:
   - a new built-in component, `binary`, detects images, documents, archives, audio, video and fonts by their first
     bytes. It declares no content type, so it decodes nothing, and a binary body is still bytes (ADR 0036);
   - `xml` detects an XML declaration;
   - `text` detects HTML and scripts.

   The table of first bytes is the `infer` crate's, which `legacy:content-type` uses (ADR 0145).
3. **A detector is told which type is asked about**, in `content/detect`'s `hint`, which the schema had and nothing
   sent. Octets can be of several types: JSON is text too. A component answers the type asked about when the octets
   are of it, and the registry prefers that answer to an earlier component's. So `text` says `text/plain` when that is
   asked about and not otherwise, and `xml` reads a document with no declaration when an XML type is.
4. **A member of a document is its text, or else the octets its text is the base64 of**, which is how JSON carries
   octets. A value that is not text, such as a number, has no octets and no type.
5. **A real label is still taken at its word** (ADR 0049): JSON labelled `text/plain` is not JSON. When a pact's
   `contentType` rule contradicts its own label, no reply passes the upgraded contract, and `janus upgrade` says so.
6. **A message's own type is detected only as one a component reads.** Detection there says how to read the body. A
   producer that gave no type is not held to `image/png` when its contract expects `application/octet-stream`.

## The differences from v1–v4 that stay

20 of the 41 entries leave the upgrade ledger. These stay, and one is new:

| The reply | v1–v4 | Contract | Why it stays |
|---|---|---|---|
| A value that is not text, under a rule for JSON or text (13) | pass | fail | Decision 4. Any such value passes today's rule, so the rule says nothing about it; `number` or `boolean` does |
| Content labelled `text/plain`, under a rule for JSON or HTML (5) | pass | fail | Decision 5. The pact contradicts itself |
| HTML labelled `text/plain`, under a rule for text (1) | fail | pass | Decision 5, the other way round |
| The text `true`, under a rule for JSON (2) | fail | pass | v1–v4 read `true` as base64, by accident. It is JSON |
| Text that is a PNG's base64, under a rule for text (1, new) | fail | pass | Decision 4. It is a PNG, and it is also text |

## Alternatives considered

- **Always detect, and use the label only when nothing is detected.** This is nearest to v1–v4. ADR 0049 rejected it: a
  provider that labels JSON as text has a defect, and a contract should find it.
- **Have the text component answer `text/plain` for any UTF-8.** ADR 0077 rejected that, since it would claim every body no
  other component recognises. Telling it what is asked about removes the objection.
- **Convert a contradicted rule to something its example passes**, such as `not-empty`. It would hide the contradiction and
  admit any body.
- **Record in the contract that an upgraded shape sniffs.** A member that exists to reproduce another verifier's reading does
  not belong in the format.
- **Leave binary types to a declared component.** `contentType` on a binary body is what `withBinaryFile` writes in every
  Pact client, so every user of it would need one.

## Consequences

- A contract that asks for `image/png` in a file upload, or in a base64 member, has it checked, whether a facade or
  `janus upgrade` wrote it.
- `binary` is now a built-in component's name, so a project cannot declare a component of that name.
- An unlabelled XML or HTML message is now read as a document or as text, where it was octets.
- A declared component is sent `hint`. One that ignores it behaves as it did.
- Types with no signature (CSV, YAML, forms, `+json` and `+xml` types) are still known only by their label.
