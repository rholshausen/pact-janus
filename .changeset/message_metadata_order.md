---
engine: patch
---

# A message's contract is the same bytes each time it is written

A contract converted from a pact's message, by `janus upgrade` or by an SDK's compatibility facade, recorded the
message's metadata in an order that changed from one run to the next, so two runs that each wrote the file
afresh wrote different files. The metadata is now recorded by name. A contract already written says the same
thing, and a test run that merges into it leaves it as it is.
