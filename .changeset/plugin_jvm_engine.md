---
engine: minor
---

# `interaction_contents` can set up a plugin's contents as pact-jvm does

In `consumer-session/add-pact-interaction`, `interaction_contents` takes `library: pact-jvm`, which sets
up what the plugin answers as pact-jvm does (ADR 0118). Each body of an HTTP interaction is then compared
with its own plugin configuration. It also takes `content_type_header`.

`using_plugin`'s `version` is now optional, and so is the second argument of `janus-plugin-bridge`. With
none, the newest installed plugin is loaded, and the contract records its version. A plugin's mock takes a
`transport-config` option. Use the bridge from this release.
