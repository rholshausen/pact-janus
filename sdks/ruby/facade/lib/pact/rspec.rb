# frozen_string_literal: true

require "rspec"
require "pact"
require_relative "rspec/consumer"
require_relative "rspec/message"
require_relative "rspec/provider"

RSpec.configure do |config|
  config.define_derived_metadata(file_path: %r{spec/pact/}) { |metadata| metadata[:pact] = true }

  # A consumer's tests are under +providers+, one directory for each provider they are about, and a provider's
  # under +consumers+.
  config.define_derived_metadata(file_path: %r{spec/pact/providers/}) do |metadata|
    metadata[:pact_entity] = :consumer
  end
  config.define_derived_metadata(file_path: %r{spec/pact/consumers/}) do |metadata|
    metadata[:pact_entity] = :provider
  end

  # Pact's tests run only when they are asked for, with <tt>--tag pact</tt>.
  config.filter_run_excluding :pact
end
