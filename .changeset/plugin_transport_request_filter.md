---
engine: minor
---

# A request filter can change the request a pact plugin's transport sends, and the plugin's output is in the report

A `before-request` hook on a pact plugin's transport (`grpc`) now sees the request the plugin prepared,
and can change it (ADR 0114). The request has `metadata`, `binary-metadata` and `body`, with any
`--header` already in its metadata. To verify a gRPC provider that needs a token, declare
`parts.request.metadata` in the hook's `changes`. In an SDK, declare `metadata` in the request filter's
changes. Neither SDK changes. The hook no longer sees `pact`, `key` and `provider-state`, so it can no
longer change the pact that the provider's answer is compared with.

The plugin's output lines are on the interaction's result as `output`, and in the run's report,
which `janus verify` and both SDKs print. The engine removes the colours the plugin writes them in.

A transport can declare `prepares`, and then builds its request in a call of its own, `transport/prepare`.
Its send also carries `prepared-from`, the parts the request was built from. Any transport's send can
answer with `output`. Use the `janus-plugin-bridge` from this release, not an older one.

Two fixes to redaction:

- A declared component's `credential-members` now apply when the engine has no transport of that kind
  itself. Before, they were ignored.
- When one check finds several mismatches, credentials are now replaced in each of them. Credentials are
  also replaced in the error of a transport that fails an exchange.
