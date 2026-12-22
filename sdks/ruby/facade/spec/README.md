# The facade's specs

`facade_spec.rb` is this project's. The rest are the pact gem's own, from
[pact-ruby](https://github.com/pact-foundation/pact-ruby) at `bbce15b` (2.1.2), under its MIT licence
([`LICENSE-pact-ruby`](../LICENSE-pact-ruby)): the specs of the matchers, the generators, the builders and
the interaction's contents (`lib/`), its test app's HTTP, message and Kafka consumer tests, with the consumers
they test (`internal/`), and its zoo example's (`pact/`, `zoo_app/`). They are as it has them but for two
things, and RuboCop leaves them alone:

- One line of `generators_spec.rb`, which pinned a date's example with its format's quotes in it
  (`2000-01-31'T'13:45:30`), and says so where it is changed.
- A `skip:` on what the facade does not do: the contexts that need a plugin, until staged plan S6.1b6c, and the
  example that reads a `reference` back from the pact, which a contract does not record.

`spec_helper.rb` stands in for the Kafka consumers' base class, and for `Rails`, whose logger they write to.

`bundle exec rspec` from `sdks/ruby` runs them in a process of their own (`spec/facade_spec.rb`), and
`bundle exec rspec` from `sdks/ruby/facade` runs them alone.
