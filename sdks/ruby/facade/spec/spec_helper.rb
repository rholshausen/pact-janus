# frozen_string_literal: true

require "pact/rspec"
require "faraday"
require_relative "../../spec/support/engine_under_test"

$LOAD_PATH << __dir__

# The pact gem's Kafka test is of consumers in its Rails test app, over sbmt-kafka_consumer. They need no more
# of either than this.
module Sbmt
  module KafkaConsumer
    class BaseConsumer
      def self.consumer_klass = self
    end
  end
end
require_relative "internal/app/consumers/pet_json_consumer"

RSpec.configure do |config|
  config.order = :random
  # The pact gem runs its unit tests and its pact tests as two suites. Here they are one.
  config.exclusion_filter.delete(:pact)
  # What needs a plugin runs in sdks/ruby/plugin-tests.
  config.filter_run_excluding plugins: true
  config.before(:suite) { EngineUnderTest.choose }
  # Its tag. Rails is there only while an example runs, since it would move where contracts are written.
  config.before(:each, :skip_windows) { stub_const("Rails", double(logger: Logger.new(nil))) }
  config.before(:each, file_path: /grpc_interaction_builder/) do
    stub_const("Rails", double(root: Pathname(__dir__).join("internal")))
  end
end
