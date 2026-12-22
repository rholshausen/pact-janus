# frozen_string_literal: true

module Pact
  module Provider
    # What a suite said of the provider it verifies: how each kind of its interactions is reached, which pacts
    # to verify, and what its states and messages do. An environment variable is read before the option it is
    # named for, as the pact gem has it.
    class PactConfig
      KINDS = %i[http grpc async].freeze

      class ProviderConfigurationError < Pact::Error; end

      # +http+, +grpc+ and +async+ are each that kind's options, or +nil+ when the suite has none of it.
      attr_reader :provider_name, :http, :grpc, :async, :states, :message_handlers,
                  :before_state, :after_state

      def initialize(kind, provider_name:, opts: {})
        kinds = kind == :mixed ? opts.slice(*KINDS).compact : { kind => opts }
        raise ArgumentError, "mixed_pact_provider needs opts of http:, grpc: or async:" if kinds.empty?

        @provider_name = provider_name
        @http, @grpc, @async = kinds.values_at(*KINDS)
        # One run has one source: HTTP's options say which when more than one kind's do, then gRPC's.
        @options = [opts.except(*KINDS), @async, @grpc, @http].compact.reduce(:merge)
        @states = {}
        @message_handlers = {}
        (@async&.dig(:message_handlers) || {}).each { |name, handler| new_message_handler(name, &handler) }
      end

      def new_provider_state(name, opts: {}, &)
        state = ProviderStateConfiguration.new(name, opts:)
        state.instance_eval(&)
        state.validate!
        raise ProviderConfigurationError, "provider state #{name} already configured" if states.key?(name)

        states[name] = state
      end

      def new_message_handler(name, opts: {}, &block) # rubocop:disable Lint/UnusedMethodArgument
        if message_handlers.key?(name)
          raise ProviderConfigurationError, "message handler for #{name} already configured"
        end

        message_handlers[name] = block
      end

      def before_setup(&block) = @before_state = block
      def after_teardown(&block) = @after_state = block

      def new_verifier = BaseVerifier.new(self)

      def log_level = @options[:log_level]
      def logger = @options[:logger]

      def pact_dir
        @options[:pact_dir] || (defined?(Rails) ? Rails.root.join("pacts").to_s : "pacts")
      end

      def pact_uri = option(:pact_uri, "PACT_URL")
      def broker_url = option(:broker_url, "PACT_BROKER_BASE_URL")

      # The credentials the broker, or a pact's URL, is asked with.
      def broker_auth
        token = option(:broker_token, "PACT_BROKER_TOKEN")
        return { kind: "bearer", token: } if token

        username = option(:broker_username, "PACT_BROKER_USERNAME") or return
        { kind: "basic", username:, password: option(:broker_password, "PACT_BROKER_PASSWORD").to_s }
      end

      # The broker's own selectors, or one for each of the consumer's tags, as today's verifier writes them.
      def consumer_version_selectors
        selectors = option(:consumer_version_selectors, "PACT_CONSUMER_VERSION_SELECTORS")
        selectors = parsed(selectors) if selectors.is_a?(String)
        selectors = [selectors] if selectors.is_a?(Hash)
        return selectors if selectors&.any?

        list(:consumer_version_tags, "PACT_CONSUMER_VERSION_TAGS").map { |tag| { tag:, latest: true } }
      end

      def enable_pending? = flag(:enable_pending, "PACT_VERIFIER_ENABLE_PENDING")
      def include_wip_pacts_since = option(:include_wip_pacts_since, "PACT_INCLUDE_WIP_PACTS_SINCE")

      def fail_if_no_pacts_found?
        flag(:fail_if_no_pacts_found, "PACT_FAIL_IF_NO_PACTS_FOUND", default: true)
      end

      def publish? = flag(:publish_verification_results, "PACT_PUBLISH_VERIFICATION_RESULTS")
      def provider_version = option(:provider_version, "PACT_PROVIDER_VERSION")
      def provider_version_branch = option(:provider_version_branch, "PACT_PROVIDER_BRANCH")
      def provider_version_tags = list(:provider_version_tags, "PACT_PROVIDER_VERSION_TAGS")
      def provider_build_uri = option(:provider_build_uri, "PACT_PROVIDER_BUILD_URL")

      private

      def option(name, variable)
        [ENV.fetch(variable, nil), @options[name]].find { |value| !value.nil? && value != "" }
      end

      def flag(name, variable, default: false)
        value = option(name, variable)
        value.nil? ? default : value.to_s == "true"
      end

      # A variable's items are separated by commas.
      def list(name, variable)
        value = option(name, variable)
        value.is_a?(String) ? value.split(",").map(&:strip) : Array(value)
      end

      def parsed(selectors)
        JSON.parse(selectors)
      rescue JSON::ParserError
        raise ProviderConfigurationError, "PACT_CONSUMER_VERSION_SELECTORS is not JSON, as " \
                                          "[{\"mainBranch\": true}] is: #{selectors}"
      end
    end
  end
end
