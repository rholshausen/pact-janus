# Fixtures

- `plugin/plugin.proto` is pact-plugins' `proto/plugin.proto`, unchanged, at commit
  `8d98e655abc7524b0d81cbc15f8f5aa15999571f` (2023-02-07), under pact-plugins' MIT licence (Copyright
  (c) 2021 Pact Foundation). It is the file the descriptors in
  [`corpora/verifier/plugins/protobuf-message`](../../../../corpora/verifier/plugins/protobuf-message/)'s
  pact were compiled from, with the fields added since, so the contract a test records from it reads
  that fixture's messages (ADR 0123 decision 6).
- `orders/orders.proto` is this repository's own, written to exercise every mapping the component makes:
  scalars of each width, `bytes`, an enum, `repeated`, `map`, a nested message, a `oneof`, a proto3
  `optional`, a well-known type and a message that contains itself.
- `imports/shipment.proto` imports `orders.proto` from the directory beside it, so it is read only with
  `orders/` as an import path, as `janus derive -I` gives it.
