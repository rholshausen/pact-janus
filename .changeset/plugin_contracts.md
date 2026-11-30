---
engine: minor
---

# `janus upgrade` converts an interaction that needs a pact plugin, and `janus verify` verifies the contract

A contract now has a form for an interaction that a pact plugin configured (ADR 0115). A body the plugin
compares is its bridge's `compare-contents` operator, and a field-level rule is its `match-field`. An
exchange over the plugin's transport (`grpc`) is recorded as its bridge drives it. Each interaction lists
its plugins and their versions in `plugins`. A plugin's configuration, such as the protobuf plugin's
descriptors, is stored once, by its digest, in the contract's new `plugin-configurations`. A
configuration that is missing or does not match its digest is `contract-invalid`.

`upgrade/pact` takes `options.plugin-bridge`, as `verification/verify` does, and `janus upgrade` finds
the bridge as `janus verify` does. Without a bridge, the interaction is still left out, and its
`interaction-dropped` finding now says why. A generator the plugin provides is dropped, with a
`generator-dropped` finding. When `verification/verify` and `verification/explain` are given
`options.plugin-bridge`, they also start a bridge for each plugin a contract names. Use the
`janus-plugin-bridge` from this release.

Credentials in a recorded exchange's metadata (`authorization`, `proxy-authorization` and `cookie`) are
redacted.
