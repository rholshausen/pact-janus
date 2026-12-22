---
ruby-sdk: minor
---

# A suite written with the pact gem runs on the engine

`pact_janus_facade`, a second gem of this release, has the pact gem 2.x's API. For consumer tests it has
`has_http_pact_between`, `has_message_pact_between`, `has_grpc_pact_between` and the plugin ones,
`new_interaction`, the builders' calls, and every matcher and generator. It answers to `require "pact/rspec"`, so a suite moves by its `Gemfile` alone:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

A test records what `janus upgrade` would write from the pact the gem writes. What each call does, and the few
that differ, is in the
[consumer test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby).
A test that uses a pact plugin, gRPC's included, runs through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE`
names.

For provider tests it has `http_pact_provider`, `message_pact_provider`, `grpc_pact_provider` and
`mixed_pact_provider`, `provider_state`, `handle_message`, `Pact.configure`, the pact gem's environment variables and
`rake pact:verify`. A test is one run of the SDK's `Verifier`, with the Rack application or the Gruf services served
while it lasts. The
[provider test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/provider-test-migration.md#pact-ruby)
say what each does. A test whose filter admits no interaction, or that handles no message of the pact's description, fails
here, where the pact gem passed it.

The pact gem's 1.x API is not in it.
