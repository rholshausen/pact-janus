# 0144 — Apply a v1–v4 rule about text to a JSON value's text, and require text in the contract

- **Status**: accepted
- **Date**: 2026-12-23
- **Plan tasks**: S1.47; found by S6.1b6d; S1.49 (what it leaves)
- **Evidence**: `pact_matching` 2.2.0's `json.rs`, `MatchingRule::match_value`, and `match_metadata_value`;
  `pact_verifier_cli` 1.5.0 over some 30 rules, each sent up to 18 values; the fixtures
  `matching-rules/text-rules-on-json-values` and `messages/text-rules-on-metadata`

## Context

Today's verifier applies `regex`, `include`, `date`, `time` and `timestamp` to any JSON value, reading one that
is not a string as the JSON text it writes for it: `null`, `100`, `[1,2]`, `{"a":1}`, compact and with an
object's members by name. So a `regex` of `.*` passes `null`, and a `date` of `yyyy` passes the number 2026.
`janus verify` failed each as `Expected a string but got null`, except a `regex` on a number or a boolean. A
provider moving to it would fail on replies that pass today.

The shape language's operators are not those rules. `include` and the date operators read text, and `regex`
text, a number or a boolean.

## Decision

1. **The v1–v4 compiler applies these rules to `legacy:json-text` of the value**: text as it is, anything else
   as today's verifier writes it. It does so for a body's values and for a message's metadata, which a producer
   sends as JSON. A path, a header, a query or form value and XML are text already. An absent value stays absent.
2. **`janus upgrade` still writes the shape operator, and reports what the rule admitted besides** as a
   `rule-narrowed` judgement: for a `regex`, when its pattern admits `null`, a list or an object; for an
   `include`, always; for a date or time, when the pact's example is all digits, so that a number could be one.

## Alternatives considered

- **Widen the shape operators.** A contract would then say that `null` is a date. It is new, so nothing depends
  on its reading a value that is not text.
- **Write the union in the contract**, `null` and a list among its alternatives. Each would be a variant to
  serve or replay, for a reply no consumer's author had in mind.
- **Keep failing them in `janus verify`**, as mistakes in the pact. They may be, but a verdict that changes on
  moving is what stage 1a exists to prevent, and the finding tells the author when the pact is upgraded.
- **A finding for every such rule.** Most patterns admit nothing but text, and a finding that is never true of
  a pact teaches its reader to skip them.

## Consequences

- Both verifiers agree on every value in the fixtures. The 16 replies a contract refuses are in
  `corpora/verifier/upgrade-disagreements.json`.
- The plan of a v1–v4 pact shows `legacy:json-text` around the value under such a rule, and a mismatch quotes the
  text: `Expected 'null' to match …`.
- A pattern is tried on a few small lists and objects, so one that admits only a particular list is not
  reported.
- `contentType`, and `boolean` on the text `"true"`, also differ from today on a JSON value. They are not rules
  about text, and are S1.49.
