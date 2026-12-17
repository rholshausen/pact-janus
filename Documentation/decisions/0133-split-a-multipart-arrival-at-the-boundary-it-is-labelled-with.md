# 0133 — Split a multipart arrival at the boundary it is labelled with

- **Status**: accepted
- **Date**: 2026-12-18
- **Plan tasks**: S6.11
- **Evidence**: [the Drift team's feedback](../feedback/drift-pact-8291.md), item 11;
  `engine/kernel/tests/multipart_messages.rs`, which records a bundle message with one boundary and
  verifies it against a producer that writes another; `engine/kernel/tests/multipart_part_types.rs`'s
  `a_request_is_split_at_its_own_boundary_whatever_the_contract_recorded`;
  `corpora/components/multipart/decode-at-the-labels-boundary.json`;
  [ADR 0047](0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)
  decision 2, [ADR 0040](0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md)
  decision 5

## Context

The first project outside this repository to write a Janus contract, Drift's bundle contract for
PactFlow, records a message whose body is `multipart/form-data`. Its consumer test declared the type it
reads, boundary included (`content("multipart/form-data; boundary=DRIFT-BOUNDARY-MARKER", …)`), and
its provider test produced the bundle labelled with its own type. A bundle with another boundary failed
as `could not be decoded as 'multipart/form-data; boundary=DRIFT-BOUNDARY-MARKER': incomplete multipart
stream`, whatever the producer labelled it.

A declared content type is a decode instruction (contract-file spec §5.5): it chooses the component,
and the shape applies to the document that comes out. ADR 0047 decision 2 already said that a boundary
is not part of what a type declares. It frames the octets it labels, and an arrival names its own. But
it applied that only when the declared type names no boundary, which is what `janus upgrade` writes,
and kept "a declared boundary is still the one used". The native DSLs write whatever the test says,
and a test that copies its type from the code it tests names a boundary. So a contract recorded with a
boundary rejects every arrival with another, though nothing the consumer's shape describes differs. On
the consumer side it is worse: an HTTP client's form data draws a boundary per request, so a mock
whose contract names one refuses the consumer's own client. And the failure says nothing about a
boundary, because the `content-type-differs` warning compares types without their parameters.

The v1–v4 path never had the problem: it decodes a reply under its own label, "because its boundary is
its own" (ADR 0040 decision 5).

## Decision

1. **A multipart slot labelled with a boundary is split at it, whatever boundary the declared type
   names.** The multipart component takes the boundary from the slot's label when the label is a
   multipart type that names one, and from the declared type otherwise. This supersedes ADR 0047
   decision 2's "a declared boundary is still the one used". The component, which knows what a
   boundary is, decides it; the kernel's rule that a declared type chooses the component is unchanged,
   and so is the interface.
2. **A body that does not split says which boundary it was split at, and which its first delimiter
   line names when that is another.** An unlabelled arrival, or one labelled without a boundary, is
   still split at the declared one, and the decode failure ends `split at the boundary 'X', but the
   body's first delimiter names 'Y'`. The delimiter line is read for the message only: a body is never
   split at a boundary guessed from its octets.
3. **A test that relies on one boundary pins it where it is a value.** The boundary is no longer a
   constraint, so a consumer whose parser expects one, as PactFlow's does, says so in the shape: on a
   message's `contentType` metadata, or an HTTP body's `Content-Type` header.

## Alternatives considered

- **Decode an arrival under its own label whenever its type agrees with the declared one, in the
  kernel.** One rule for every component, but it hands the label every parameter, and not every
  parameter frames the octets: a protobuf type's `message` (ADR 0123) says how the consumer reads them,
  and a producer's label must not change it. Which parameters are the arrival's own is the component's
  knowledge.
- **Have the handshake list the parameters an arrival's label supplies.** It would let the kernel apply
  decision 1 for any component, at the cost of growing the handshake for one parameter of one built-in
  component. If a second component needs it, this is the way to generalise.
- **Warn `content-type-differs` when parameters differ.** It would have told Drift why, but the
  arrival would still not decode, which is the defect.
- **Split an unlabelled body at the boundary its first delimiter names.** It would decode more, but
  it is a guess, and a body whose preamble happens to start with `--` would be split at the wrong one.

## Consequences

- A contract that names a boundary now verifies a producer, and serves a consumer's client, that
  writes another. A test that was failing only because of the boundary passes.
- A test that relied on the boundary being checked, as Drift's did, passes too, until it pins the type
  on the metadata or header (decision 3). The feedback document says so.
- What a mock or a verifier produces is unchanged: it is still encoded with the declared boundary.
- **Tripwire**: a second content type whose parameters frame the octets (a `charset` once S6.5 decodes
  by it) means decision 1 belongs in the handshake, as the second alternative describes.
