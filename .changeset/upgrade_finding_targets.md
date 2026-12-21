---
engine: patch
---

# An upgrade finding's `target` points at the interaction it is about

`janus upgrade` writes a contract's interactions in order of their description, and gave each finding the index
its interaction had in the pact. So for a pact in another order, or one with an interaction left out, `target`
named another interaction, and for a v3 message pact it named a `messages` member no contract has. It is now
the interaction's place in the contract. `path`, into the pact, was right and has not changed.
