# pact_janus_facade

The API of the [pact gem](https://github.com/pact-foundation/pact-ruby) 2.x, on the Pact Janus engine. A suite
written with that gem runs unchanged with this gem in its place:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

It is ported from pact-ruby at `bbce15b` (2.1.2), under its MIT licence ([`LICENSE-pact-ruby`](LICENSE-pact-ruby)),
and is not on RubyGems. What each call does here is in the migration notes, for
[consumer tests](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby)
and for [provider tests](https://github.com/rholshausen/pact-janus/blob/main/Documentation/provider-test-migration.md#pact-ruby).
A provider in Rack 3 needs the gem `rackup` in its bundle to be served, and a gRPC provider needs `gruf`.
