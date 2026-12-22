# pact_janus_facade

The API of the [pact gem](https://github.com/pact-foundation/pact-ruby) 2.x, on the Pact Janus engine. A suite
written with that gem's HTTP or message consumer DSL runs unchanged with this gem in its place:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

It is ported from pact-ruby at `bbce15b` (2.1.2), under its MIT licence ([`LICENSE-pact-ruby`](LICENSE-pact-ruby)),
and is not on RubyGems. What each call does here, and what is not here yet, is in the
[migration notes](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby).
