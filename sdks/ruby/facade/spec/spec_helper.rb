# frozen_string_literal: true

require "pact/rspec"
require "faraday"
require_relative "../../spec/support/engine_under_test"

$LOAD_PATH << __dir__

RSpec.configure do |config|
  config.disable_monkey_patching!
  config.order = :random
  # The pact gem runs its unit tests and its pact tests as two suites. Here they are one.
  config.exclusion_filter.delete(:pact)
  config.before(:suite) { EngineUnderTest.choose }
end
