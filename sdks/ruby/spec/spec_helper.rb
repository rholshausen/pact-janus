# frozen_string_literal: true

require "pact_janus"
require_relative "support/spec_documents"

RSpec.configure do |config|
  config.disable_monkey_patching!
  config.order = :random
  config.expect_with(:rspec) { |expectations| expectations.syntax = :expect }
end
