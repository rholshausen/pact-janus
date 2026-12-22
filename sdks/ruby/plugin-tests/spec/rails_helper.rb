# frozen_string_literal: true

# What a suite's own rails_helper does: loads its application, which is the pact gem's test app. The rest
# stands in for what that app has of sbmt-kafka_producer, which needs a native Kafka client.
ENV["RAILS_ENV"] = "test"

require "dry-initializer"
require "gruf"
require "combustion"

# It is spec/internal, from the directory the suite is run in.
Combustion.initialize! :action_controller do
  config.log_level = :fatal
end

module Sbmt
  module KafkaProducer
    # Gives its client the message it is asked to publish.
    class BaseProducer
      extend Dry::Initializer

      option :client
      option :topic

      def sync_publish(payload, options = {}) # rubocop:disable Naming/PredicateMethod
        client.produce_sync(payload:, **options, topic:)
        true
      end
    end
  end
end
