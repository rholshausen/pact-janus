# 0145 — Detect a v1–v4 `contentType` from the octets alone, and read every other type rule as today reads its value

- **Status**: accepted; amends [ADR 0049](0049-match-a-content-type-against-the-arrivals-own-octets-and-labels.md)
  decision 4 (the v1–v4 path no longer asks the content registry)
- **Date**: 2026-12-23
- **Plan tasks**: S1.49; found by S1.47; S1.50 (what it leaves)
- **Evidence**: `pact_matching` 2.2.0's `match_content_type`, `convert_data`, `match_text`, `match_octet_stream` and
  `match_metadata_value`; `pact_verifier_cli` 1.5.0 and `janus verify` over some 5,700 generated interactions;
  the fixtures `matching-rules/content-type-on-json-values`, `bodies/type-rules-on-text-and-octets` and
  `messages/type-rules-on-metadata`

## Context

S1.49 said that a `contentType` or a `boolean` rule on a JSON value differs from today. Measured over every place
a reply can carry a rule, the differences were wider.

- **`contentType` differed everywhere.** Today's verifier finds the type of octets in steps: the `infer` crate, by
  their first bytes; then the MIME database of the machine it runs on; then `pact_models`' own patterns. ADR 0049
  asked the content components, of which only JSON's detects anything. So `image/png`, `text/plain` and
  `text/html` all failed, in a JSON value, a header, a multipart file or a whole body.
- **A `boolean` rule** passes the JSON strings `"true"` and `"false"` today.
- **A number rule on a message's metadata** was read as if the value were text: `100` failed `integer`, and
  `"100"` passed. Today's verifier compares metadata as JSON, and does the opposite.
- **A number or boolean rule on a whole text body** never passed: the body was read as a JSON string, not as text.

The machine's database makes today's answer depend on the machine: with the one a Linux desktop installs, the
JSON value `[1]` is `text/x-mpl2`, and with none it is JSON.

## Decision

1. **`legacy:content-type` decides a v1–v4 `contentType` rule from the octets**, with today's steps and the same
   `infer` crate: its answer is final; otherwise octets with no NUL are `text/plain`, and also what `pact_models`
   reads them as; otherwise they are `application/octet-stream`. No label and no component is asked.
2. **The machine's MIME database is left out.** A verdict must not change with the machine that reaches it.
3. **A JSON value's octets are `legacy:json-octets` of it**: those a string is the base64 of, or else its text; for any
   other value, the JSON text ADR 0144 describes.
4. **Every other type rule reads its value as today does.** A `boolean` rule on a JSON value reads its text. Metadata
   is JSON. A whole text body is text. Octets fail a rule today's verifier has no reading of them for.
5. **`janus upgrade` keeps the shape's `content-type`**, whose meaning ADR 0049 gives, and reports the difference as a
   `rule-narrowed` judgement. A `boolean` rule whose example is the text `true` or `false` becomes the pattern that
   admits both; any other stays `boolean`.

## Alternatives considered

- **Give the JSON, text and XML components detectors, and keep asking them.** Their answers would have to be today's
  answers, step for step, which a declared component's cannot be. Detection for contracts is S1.50's question.
- **Use the machine's database, as today does.** It is the only way to agree on every machine, and makes a
  provider's build pass on one and fail on another.
- **Report every upgraded `boolean` rule**, since each admitted text too. Nearly every pact has one, and nearly none
  means it.

## Consequences

- The kernel depends on `infer`, a pure-Rust table of first bytes, for `engine/kernel/src/legacy/` only.
- **Two differences from today's verifier remain, deliberately.** Octets only the machine's database knows are what
  they are with none. And octets that are not UTF-8, labelled as text, are detected as what they are in a multipart
  part and refused in a body, where today's verifier does one or the other by the label's subtype.
- **An upgraded `contentType` rule can fail the pact's own example**, because no built-in component detects a PNG, and
  because a declared type decides first. That was so before, with no finding. S1.50 is to settle it.
