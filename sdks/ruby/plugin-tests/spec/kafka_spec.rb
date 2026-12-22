# frozen_string_literal: true

# The pact gem's Kafka test, whose protobuf message the facade's own suite leaves out.
load File.join(Plugins::FACADE, "spec/pact/providers/pact-ruby-v2-test-app/kafka_spec.rb")
