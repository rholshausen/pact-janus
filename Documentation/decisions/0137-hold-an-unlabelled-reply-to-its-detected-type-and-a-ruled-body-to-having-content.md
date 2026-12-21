# 0137 — Hold an unlabelled reply to its detected type, and a ruled body to having content

- **Status**: accepted; amends [ADR 0036](0036-read-text-bodies-through-a-text-component-and-unclaimed-bodies-as-bytes.md)
  decision 4 (a reply with no type no longer agrees with every type) and
  [ADR 0047](0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)
  (the header a contract checks the type on is not always `optional`)
- **Date**: 2026-12-21
- **Plan tasks**: S1.42 (the legacy compiler and `janus upgrade`); found by S6.13; S1.43 (what it leaves)
- **Evidence**: pact-reference as `pact_verifier_cli` 1.5.0 builds it: `HttpPart::content_type` and
  `detect_content_type_from_string`, `ContentType::is_equivalent_to`, `pact_matching::match_body` and
  `match_body_content`; S1.1's `bodies/unlabelled-reply`, `bodies/empty-reply` and
  `messages/text-contents` fixtures

## Context

Today's verifier takes three steps before it compares a body, and `janus verify` differed at each.

- **A reply's type.** It is the reply's `Content-Type`, and when there is none, or one that is not a type,
  it is detected from the octets: XML, HTML or JSON when the text starts as one does, and `text/plain`
  otherwise, octets that are not UTF-8 included. `legacy:body-type` let a reply with no label agree with
  any type, so an unlabelled CSV, form or binary reply passed here and fails today, whatever is in it.
- **Whether two types agree.** `application/xml` and `text/xml` are one type, and a `+suffix` is not
  compared when the pact's type has no parameters. `legacy:body-type` failed both.
- **Whether there is a body.** A reply with none fails before any rule is applied. The plan applied the
  rule to the empty text, which a `type` rule, or a pattern such as `.*`, admits.

## Decision

1. **`legacy:body-type` takes the detected type as a third child**, `$.response.detected-type`, and holds
   the reply to it when it is there. The verification captures it, with today's own function, only for a
   body that has content and no label that is a type. The plan shows both, so `explain` says which was used.
   An empty reply has neither, and the check passes: the body's own check fails it.
2. **`legacy:body-type` finds two types to agree as `ContentType::is_equivalent_to` does**, the XML types and
   the suffix included, and so does the pattern `janus upgrade` writes for it.
3. **A rule on a whole text or binary body is applied only when the body has content**: the rule goes under a
   `flow:if` on `expect:not-empty`. Equality admits no empty body, and a document of any other type is
   absent when its body is empty, so neither changes. An empty JSON string is two octets, and still a body.
   A multipart part is not a whole body: today compares an empty one, and so does the plan.
4. **`janus upgrade` requires the `Content-Type` when the pact's own body, sent with no label, would not be
   detected as its type**, and leaves it `optional` when it would. A header's shape cannot read the octets,
   so this asks of the example what today asks of each reply. The finding says which was written.
5. **A `type` rule on a whole text or binary body upgrades to `not-empty`.** The slot holds text or octets
   whatever arrives, so having some is what the rule asks. A pattern that admits the empty text is
   reported as `empty-body-admitted`, `lossy`.

A message's contents are compared by the same steps, and decisions 3 to 5 apply to them.

## Alternatives considered

- **Detect the type through the content registry**, as `match:content-type` does (ADR 0049). It answers
  what the components recognise, not what today's three patterns do: today takes `-5` as text and a PNG as
  text, and the verdict turns on it.
- **Have the action read the body and detect the type itself.** By then the body is decoded, and what its
  octets started with is gone.
- **Leave the contract's header `optional` and report it.** A contract would pass every unlabelled CSV reply
  that the pact fails. The upgrade prefers a false failure to a false pass (ADR 0135).
- **Fail an empty reply in the engine, before the plan.** The plan is where every other check is, and what
  `explain` shows.

## Consequences

- A provider that sends a CSV, form, YAML or binary reply with no `Content-Type`, to a pact that names the
  body's type and no header, now fails `janus verify`, as it fails today. So does one whose body is empty
  where the pact has a rule on the whole body. A reply labelled `application/xml` for a `text/xml` body, or
  with another suffix, now passes.
- A contract converted from such a pact has a required `content-type`, where it had an `optional` one, so a
  mock always serves it and there is no variant without it.
- A contract still differs from its pact in two ways, each reported: an unlabelled reply that is detected as
  another type than the pact's own body is, and an empty body under a pattern that admits no text. They are
  in `corpora/verifier/upgrade-disagreements.json`.
- A v4 message whose contents name a type its metadata does not is held to it as metadata by today's
  verifier, and is not here. That is S1.43.
- **Tripwire**: a pilot whose provider sends unlabelled replies on purpose. The remedy is a `Content-Type` on
  the reply, which a pact's reader needs as much as a verifier does.
