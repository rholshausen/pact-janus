---
engine: minor
---

# A consumer session records what a pact plugin configures

`consumer-session/add-pact-interaction` takes two more calls, `using_plugin` and `interaction_contents`,
and `consumer-session/create` takes `config.plugin-bridge` (ADR 0115). The plugin configures the
interaction, a mock compares its request body, and the contract names the plugin. When the plugin
generates a response body or a message, it is filled each time it is served.

`janus-plugin-bridge` contributes `<component>:configure-contents` for a content matcher, which the
matcher's catalogue entry names as `configure`. Use the bridge from this release.
