# frozen_string_literal: true

# The pact gem's Kafka test, whose protobuf message the facade's own suite leaves out, and its HTTP and
# message tests, whose contracts providers_spec.rb verifies beside the others.
%w[kafka_spec http_client_spec message_spec].each do |name|
  load File.join(Plugins::FACADE, "spec/pact/providers/pact-ruby-v2-test-app/#{name}.rb")
end
