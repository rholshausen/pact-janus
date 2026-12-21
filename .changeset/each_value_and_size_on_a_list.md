---
engine: patch
---

# A list's `eachValue` and size rules convert together

`janus upgrade`, and a compatibility facade recording a test, converted an `eachValue` rule on a list only
when it was the first rule there, and then nothing beside it: a `min` after it was dropped with no finding,
and a `min` before it dropped the `eachValue`. The contract accepted lists the pact rejects.

Both now convert, in either order, to one `each-like` with the `eachValue` rule's items and the size rules'
bounds. A `notEmpty` rule on a list is now `min: 1`, where it was no bound at all. What one shape cannot say
is a `lossy` finding that names the rule: one beside `arrayContains`, the alternatives of an `OR` after the
first, and a `min`, `max` or `type` rule that holds each value to its example's kind where the `eachValue`
rule, a `regex` say, does not. Upgrade a pact with such rules again to get the contract it should have had.
