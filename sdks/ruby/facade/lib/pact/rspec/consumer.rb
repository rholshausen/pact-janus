# frozen_string_literal: true

# What the examples of a consumer's tests, those with <tt>pact_entity: :consumer</tt>, call.
module PactConsumerDsl
  include Pact::Matchers
  include Pact::Generators

  module ClassMethods
    # +has_http_pact_between "consumer", "provider", opts: {}+, and one for each other kind of interaction.
    %i[http grpc message plugin_http plugin_sync_message plugin_async_message].each do |transport_type|
      define_method(:"has_#{transport_type}_pact_between") do |consumer, provider, opts: {}|
        _has_pact_between(transport_type, consumer, provider, opts:)
      end
    end

    def _has_pact_between(transport_type, consumer, provider, opts: {})
      declared = "has_#{transport_type}_pact_between"
      raise "#{declared} has to be declared at the top level of a suite" unless top_level?
      raise "has_*_pact_between cannot be declared more than once per suite" if @_pact_between

      @_pact_between = true
      before(:context) do
        @_pact_config = Pact::Consumer::PactConfig.new(transport_type, consumer_name: consumer,
                                                                       provider_name: provider, opts:)
      end
    end
  end

  def new_interaction(description = nil) = pact_config.new_interaction(description)
  def reset_pact = pact_config.reset_pact
  def pact_config = @_pact_config

  # Runs the block against a mock that serves every interaction the example has built.
  def execute_http_pact(&)
    if @_pact_executed
      raise Pact::Consumer::HttpInteractionBuilder::InteractionBuilderError,
            "interaction is designed to be used one-time only"
    end

    @_pact_executed = true
    pact_config.serve_all(Pact::Consumer::HttpInteractionBuilder::InteractionMismatchesError, &)
  end
end

RSpec.configure do |config|
  config.include PactConsumerDsl, pact_entity: :consumer
  config.extend PactConsumerDsl::ClassMethods, pact_entity: :consumer
  # The configuration is the suite's, and an interaction an example never served is not the next one's.
  config.after(:each, pact_entity: :consumer) { pact_config&.reset_pact }
end
