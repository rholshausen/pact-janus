# The facade's plugin tests

The tests of `pact_janus_facade` that run a pact plugin, in no release (S6.1b6c, ADR 0142). They have a bundle of
their own, for the gRPC client. `spec/pact/` and `spec/internal/` are the pact gem's own gRPC, MATT and protobuf
consumer tests and what they need, as [pact-ruby](https://github.com/pact-foundation/pact-ruby) has them at
`bbce15b` (2.1.2), under its MIT licence ([`LICENSE-pact-ruby`](../facade/LICENSE-pact-ruby)). RuboCop leaves them
alone. The rest is this project's:

- `kafka_spec.rb` runs the pact gem's Kafka test, whose protobuf context the facade's own specs leave out.
- `facade_spec.rb` is what the facade does that those tests say nothing of.
- `contracts_spec.rb`, always last, compares each contract the pact gem's tests recorded with `janus upgrade` of
  the pact the gem wrote running the same test, with the same plugins, which is under `pacts/`.

```bash
bundle install
JANUS_ENGINE=<janus-engine> JANUS_PLUGIN_BRIDGE=<janus-plugin-bridge> PACT_PLUGIN_DIR=<plugins> \
  PACT_DO_NOT_TRACK=true bundle exec rspec
```

The plugins are the pinned ones, which `.github/scripts/pact-plugins.sh` installs. Without `JANUS_PLUGIN_BRIDGE` or
`PACT_PLUGIN_DIR` every test skips, unless `JANUS_PLUGINS_REQUIRED` is set, as CI's `verifier-diff` job sets it. The
avro test skips always: that plugin is not one of the pinned. The gRPC tests need port 3009, as the pact gem's do.
