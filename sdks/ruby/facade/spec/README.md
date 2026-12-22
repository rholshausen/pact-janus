# The facade's specs

`facade_spec.rb` is this project's. The rest are the pact gem's own, from
[pact-ruby](https://github.com/pact-foundation/pact-ruby) at `bbce15b` (2.1.2), under its MIT licence
([`LICENSE-pact-ruby`](../LICENSE-pact-ruby)): the specs of the matchers, the generators, the HTTP builder and
the interaction's contents (`lib/`), its test app's HTTP consumer test and its zoo example's (`pact/`,
`zoo_app/`). They are as it has them but for one line of `generators_spec.rb`, which pinned a date's example
with its format's quotes in it (`2000-01-31'T'13:45:30`), and says so where it is changed. RuboCop leaves
them alone.

`bundle exec rspec` from `sdks/ruby` runs them in a process of their own (`spec/facade_spec.rb`), and
`bundle exec rspec` from `sdks/ruby/facade` runs them alone.
