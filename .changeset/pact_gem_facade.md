---
ruby-sdk: minor
---

# A suite written with the pact gem runs on the engine

`pact_janus_facade`, a second gem of this release, has the pact gem 2.x's API for HTTP and message consumer
tests: `has_http_pact_between`, `has_message_pact_between`, `new_interaction`, the builders' calls, and every
matcher and generator. It answers to `require "pact/rspec"`, so a suite moves by its `Gemfile` alone:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

A test records what `janus upgrade` would write from the pact the gem writes. What each call does, and the few
that differ, is in the
[consumer test migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby).
Plugin, gRPC and provider tests, and the pact gem's 1.x API, are not in it yet, and a call that declares such a
2.x test is refused by name.
