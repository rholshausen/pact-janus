# The facade's plugin tests

The tests of `pact_janus_facade` that run a pact plugin, and those of a provider in Rails, in no release (S6.1b6c,
S6.1b6d, ADR 0142, ADR 0143). They have a bundle of their own, for gRPC and Rails. `spec/pact/` and
`spec/internal/` are the pact gem's own gRPC, MATT and protobuf consumer tests, its provider tests, and what they
need, its Rails test app among it, as [pact-ruby](https://github.com/pact-foundation/pact-ruby) has them at
`bbce15b` (2.1.2), under its MIT licence ([`LICENSE-pact-ruby`](../facade/LICENSE-pact-ruby)). RuboCop leaves them
alone. They are as it has them but for the provider `plugin_matt_spec.rb` names, which says so where it is changed.
The rest is this project's:

- `facade_consumers_spec.rb` runs the pact gem's Kafka test, whose protobuf context the facade's own specs leave
  out, and its HTTP and message tests, for the contracts they record.
- `facade_spec.rb` is what the facade does that those tests say nothing of.
- `providers_spec.rb`, among the last, runs the pact gem's provider tests as its users do, by `rake pact:verify` in a
  process of their own: against the pacts under `spec/pacts/`, and against the contracts just recorded.
  `rails_helper.rb` is theirs. It loads the test app, and stands in for the Kafka producer's base class.
- `contracts_spec.rb`, also among the last, compares each contract the pact gem's tests recorded with `janus upgrade` of
  the pact the gem wrote running the same test, with the same plugins, which is under `spec/pacts/`.

```bash
bundle install
JANUS_ENGINE=<janus-engine> JANUS_PLUGIN_BRIDGE=<janus-plugin-bridge> PACT_PLUGIN_DIR=<plugins> \
  PACT_DO_NOT_TRACK=true bundle exec rspec
```

The plugins are the pinned ones, which `.github/scripts/pact-plugins.sh` installs. Without `JANUS_PLUGIN_BRIDGE` or
`PACT_PLUGIN_DIR` every test skips, unless `JANUS_PLUGINS_REQUIRED` is set, as CI's `verifier-diff` job sets it. The
avro test skips always: that plugin is not one of the pinned. The gRPC tests need port 3009, as the pact gem's do.
