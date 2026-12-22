# frozen_string_literal: true

require_relative "webmock_helpers"

# What a provider's tests, those with <tt>pact_entity: :provider</tt>, declare.
module PactProducerDsl
  module ClassMethods
    def http_pact_provider(provider, opts: {}) = _pact_provider(:http, provider, opts)
    def grpc_pact_provider(provider, opts: {}) = _pact_provider(:grpc, provider, opts)
    def message_pact_provider(provider, opts: {}) = _pact_provider(:async, provider, opts)
    def mixed_pact_provider(provider, opts: {}) = _pact_provider(:mixed, provider, opts)

    def before_state_setup(&) = _declared_pact_config.before_setup(&)
    def after_state_teardown(&) = _declared_pact_config.after_teardown(&)
    def provider_state(name, opts: {}, &) = _declared_pact_config.new_provider_state(name, opts:, &)

    def handle_message(name, opts: {}, &)
      unless pact_config&.async
        raise "handle_message can only be used with message_pact_provider or mixed_pact_provider with an " \
              "async block"
      end
      pact_config.new_message_handler(name, opts:, &)
    end

    def pact_config = @_pact_config

    private

    def _declared_pact_config
      pact_config || raise("http_pact_provider or grpc_pact_provider should be declared first")
    end

    def _pact_provider(kind, provider, opts)
      declared = kind == :async ? "message_pact_provider" : "#{kind}_pact_provider"
      raise "#{declared} has to be declared at the top level of a suite" unless top_level?
      if @_pact_config
        raise "*_pact_provider is designed to be run once per provider so cannot be declared more than once"
      end

      config = @_pact_config = Pact::Provider::PactConfig.new(kind, provider_name: provider, opts:)
      before(:context) { @_pact_config = config }
      # The example is where the suite declared it, so that RSpec's rerun line finds it.
      it("verifies #{"mixed " if kind == :mixed}interactions with provider #{provider}", caller: caller(2)) do
        pact_config.new_verifier.verify!
      end
    end
  end

  def pact_config = @_pact_config
end

RSpec.configure do |config|
  config.include PactProducerDsl, pact_entity: :provider
  config.extend PactProducerDsl::ClassMethods, pact_entity: :provider
  config.around(pact_entity: :provider) do |example|
    WebmockHelpers.turned_off { defined?(VCR) ? VCR.turned_off { example.run } : example.run }
  end
end
