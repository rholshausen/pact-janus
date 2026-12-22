# frozen_string_literal: true

module Pact
  # What +Pact.configure+ sets for every provider's tests.
  class Configuration
    class GlobalProviderConfigurationError < Pact::Error; end

    attr_reader :before_provider_state_proc, :after_provider_state_proc

    def before_provider_state_setup(&block)
      @before_provider_state_proc = block || raise(GlobalProviderConfigurationError, "no block given")
    end

    def after_provider_state_teardown(&block)
      @after_provider_state_proc = block || raise(GlobalProviderConfigurationError, "no block given")
    end
  end

  def self.configuration = @configuration ||= Configuration.new

  def self.configure
    yield configuration if block_given?
  end
end
