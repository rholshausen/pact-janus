---
engine: patch
---

# A map's `eachKey` and `eachValue` rules convert together

`janus upgrade`, and a compatibility facade recording a test, converted only the first of the rules a
v1–v4 pact declares on one map. With `eachKey` and `eachValue` on the same path, as pact_consumer's
`object_matching!` writes them, the other was lost, and when it was `eachKey` nothing said so: the
contract accepted any key.

Both now convert, in either order, to one `each-entry` that holds the keys and the values, and a `min`,
`max` or `notEmpty` rule beside them becomes its bounds. A rule `each-entry` has no place for is a
`rule-unmapped` finding that names it. Upgrade a pact with such rules again to get the contract it
should have had; it can fail a provider the old one passed, as the pact itself does.
