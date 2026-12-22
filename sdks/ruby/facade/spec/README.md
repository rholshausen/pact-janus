# The facade's specs

`facade_spec.rb` and `provider_spec.rb` are this project's. The rest are the pact gem's own, from
[pact-ruby](https://github.com/pact-foundation/pact-ruby) at `bbce15b` (2.1.2), under its MIT licence
([`LICENSE-pact-ruby`](../LICENSE-pact-ruby)): the specs of the matchers, the generators, the builders, the
interaction's contents and `Pact.configure` (`lib/`), its test app's HTTP, message and Kafka consumer tests and its
message provider's test, with the pact that verifies (`pacts/`, as the pact gem writes it), the consumers and the
producer they test and the proto file its gRPC specs name (`internal/`), and its zoo example's (`pact/`, `zoo_app/`). They are as it has them but for three
things, and RuboCop leaves them alone:

- One line of `generators_spec.rb`, which pinned a date's example with its format's quotes in it
  (`2000-01-31'T'13:45:30`), and says so where it is changed.
- A `skip:` on the example that reads a `reference` back from the pact, which a contract does not record.
- The tag `plugins:` on the Kafka test's protobuf context, which needs a plugin. That context, and the pact gem's
  gRPC and plugin tests and its other provider tests, run in [`plugin-tests`](../../plugin-tests/README.md).

`spec_helper.rb` stands in for the Kafka consumers' base class, and for `Rails`, whose logger they write to and
whose root the proto file is under.

`bundle exec rspec` from `sdks/ruby` runs them in a process of their own (`spec/facade_spec.rb`), and
`bundle exec rspec` from `sdks/ruby/facade` runs them alone.
