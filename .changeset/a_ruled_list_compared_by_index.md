---
engine: patch
---

# A v1–v4 list with a matching rule is compared as today's verifier compares it

`janus verify` compared every element of a reply's list with the first element of the pact's, and applied
the rule to the list where today's verifier applies it only to the elements. It failed replies that pass
today: `["red", "blue"]` under an `equality` rule answered with the same list, `["red", 1]` under a `type`
rule answered `["blue", 2]`, an empty list with a `min` answered with fewer, and any list with a `regex`,
`include`, `number` or `date` rule on it. Each element is now compared with the pact's at its index, one past
the pact's last with its first, and a pact's empty list is checked only to be a list. A provider can also
fail where it passed, when a later element of the pact's list asks for something its first does not.

`janus upgrade`, and a compatibility facade recording a test, convert to match. An `equality` rule on a list
holds the whole list. A list whose elements differ, in kind, in members or in their rules, becomes an `array`
of the pact's length, each element by its position, with a `rule-narrowed` finding, because a shape has no
way to say "these, then any number like the first": write one example element in the pact to admit any
length. Plans may contain a new action, `legacy:for-each-by-index`.
