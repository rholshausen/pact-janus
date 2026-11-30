---
typescript-sdk: minor
---

# pact-js's plugin API records through janus-plugin-bridge

`pact-janus/pact` supports pact-js's `usingPlugin` and `pluginContents` on an HTTP interaction, and
`usingPlugin` and `withPluginContents` on a message (ADR 0115). They used to be refused. Name the
`janus-plugin-bridge` program with the new `pluginBridge` option or `JANUS_PLUGIN_BRIDGE`. If the plugin
refuses its contents, the test fails with the plugin's message. The contract names the plugin, and
verifies through the bridge. `startTransport` is still refused. This needs an engine that supports
`config.plugin-bridge`.
