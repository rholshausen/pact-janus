---
engine: minor
---

# A consumer session runs a pact plugin's own mock

`consumer-session/start-transport` starts a pact plugin's mock, such as the protobuf plugin's gRPC one,
through `janus-plugin-bridge` (ADR 0117). It is started with every variant of its kind armed at that
point, so call `serve-variant` for each one first. The plugin matches and answers its callers itself. The
first `report-variant` for a variant it serves stops the mock, and what the plugin found is the result of
every variant it served. `add-pact-interaction` takes one more call, `create_mock_server_for_transport`,
which gives an interaction its plugin's transport. Use the bridge from this release.

In the component interface, a transport kind may declare `hosts`. `transport/start` then carries
`exchanges`, and `transport/stop` answers `reply`.
