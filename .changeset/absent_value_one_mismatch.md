---
engine: minor
---

# An absent value is one mismatch

A value that is absent is now reported as one mismatch, however many checks its shape has under it.
Before, a part, member or element left out gave one mismatch for every node of its shape: a missing
multipart part with a few members was a dozen lines saying the same thing. The mismatch kept is the
shallowest, and its new `folded` member counts the checks it stands for, which the report prints as
`(4 more checks under it failed for the same reason)`.

The verdict is unchanged, and so is the executed plan, which keeps every error. A host that counts
mismatches, or lists them, sees fewer. `folded` is an additive member of `Mismatch` (ADR 0134).
