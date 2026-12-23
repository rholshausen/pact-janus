---
engine: minor
---

# `janus upgrade` converts an interaction with no description

A pact with an interaction whose description is empty upgrades, where the whole pact was refused as `contract-invalid`.
The interaction is described by what it is, `GET /orders/1` or `a grpc message`, and a `description-made` finding says so.
A message producer finds a message by its description, so one that is upgraded needs the new one. Two such interactions
with the same states are numbered, as two with one description are, and a number is never one the pact already uses.
