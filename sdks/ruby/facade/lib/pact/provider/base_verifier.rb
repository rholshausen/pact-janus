# frozen_string_literal: true

module Pact
  module Provider
    # Verifies the provider a {PactConfig} describes: one run of the SDK's verifier, with the provider's
    # servers up while it lasts. The name is the pact gem's, whose verifiers for each kind were built on it.
    class BaseVerifier
      # The provider failed. It has the run's +result+ and its +failures+, as the SDK's own error has.
      class VerificationError < PactJanus::VerificationFailedError; end
      # The run was not one that could be made.
      class VerifierError < Pact::Error; end

      # What the pact gem's verifier waits for each reply.
      REQUEST_TIMEOUT_MS = 10_000

      def initialize(pact_config)
        @config = pact_config
      end

      def verify!
        source = source_of_pacts or return
        servers = []
        transports = transports(servers)
        run = PactJanus::ProviderRun.new(transports:, options: options(source), log_level: @config.log_level,
                                         logger: @config.logger, **source)
        handlers(run)
        run.verify
        raise VerifierError, run.leaks.join("\n") if run.leaks.any?
      rescue PactJanus::VerificationFailedError => e
        raise VerificationError.new(e.result), cause: nil
      rescue PactJanus::EngineError => e
        raise VerifierError, "the provider \"#{@config.provider_name}\" was not verified: #{e.message}"
      ensure
        servers&.each(&:stop)
      end

      private

      # Starts what serves each kind the suite has, adding it to +servers+, and answers how it is reached.
      def transports(servers)
        transports = []
        if (http = @config.http)
          servers << HttpServer.new(app: app(http), port: http[:http_port] || 0)
          transports << { transport: "http", options: at(servers.last) }
        end
        if (grpc = @config.grpc)
          servers << GrufServer.new(services: Array(grpc[:grpc_services]), port: grpc[:grpc_port] || 0)
          # Its transport is its plugin's, which is loaded once a pact names it (ADR 0111).
          transports << { transport: "grpc", options: at(servers.last), optional: true }
        end
        transports
      rescue StandardError, LoadError
        servers.each(&:stop)
        servers.clear
        raise
      end

      def at(server)
        { "base-url": "http://localhost:#{server.port}", client: { timeouts: { "request-ms": REQUEST_TIMEOUT_MS } } }
      end

      def app(http)
        http[:app] || (Rails.application if defined?(Rails) && Rails.respond_to?(:application)) ||
          raise(VerifierError, "there is no provider to verify: give opts an app:, a Rack application, or " \
                               "load Rails")
      end

      # Which pacts to verify, as the SDK's verifier takes them, or +nil+ when there are none and that is no
      # failure.
      def source_of_pacts
        auth = @config.broker_auth
        uri = @config.pact_uri
        return { urls: { urls: [uri], auth: }.compact } if uri&.match?(%r{\Ahttps?://}i)
        return { pacts: [uri] } if uri
        return { broker: broker(auth) } if @config.broker_url

        pacts = pacts_in(@config.pact_dir)
        { pacts: } if pacts.any?
      end

      def broker(auth)
        { broker: { url: @config.broker_url, auth: }.compact, provider: @config.provider_name,
          "consumer-version-selectors": @config.consumer_version_selectors,
          "include-pending": @config.enable_pending?, "include-wip-since": @config.include_wip_pacts_since,
          "provider-branch": @config.provider_version_branch, "provider-tags": @config.provider_version_tags,
          "require-pacts": @config.fail_if_no_pacts_found? }.compact
      end

      # The directory's pacts, and Janus contracts, that are about this provider.
      def pacts_in(directory)
        providers = Dir[File.join(directory, "*.json")].to_h { |path| [path, provider_of(path)] }
        found = providers.select { |_, name| name == @config.provider_name }.keys
        return found if found.any? || !@config.fail_if_no_pacts_found?
        raise VerifierError, "No pact files found in #{directory}" if providers.empty?

        raise VerifierError, "No pacts found for provider \"#{@config.provider_name}\" in directory " \
                             "#{directory}. Found providers: #{providers.values.uniq.sort.join(", ")}"
      end

      def provider_of(path)
        JSON.parse(File.read(path, encoding: "UTF-8"), max_nesting: 0).dig("provider", "name").to_s
      rescue JSON::ParserError, NoMethodError, TypeError
        raise VerifierError, "#{path} is not a pact"
      end

      def options(source)
        { filter:, publish: (publication unless source.key?(:pacts)) }.compact
      end

      # The variables that narrow a run, read as it starts.
      def filter
        names = %w[PACT_DESCRIPTION PACT_PROVIDER_STATE PACT_PROVIDER_NO_STATE]
        description, state, no_state = ENV.values_at(*names).map { |value| value unless value == "" }
        filter = { description:, state:, "no-state": (true if !state && no_state == "true") }.compact
        filter if filter.any?
      end

      def publication
        return unless @config.publish?

        unless @config.provider_version
          $stderr.puts "pact-janus: the results are not published, since there is no provider_version"
          return
        end

        { "provider-version": @config.provider_version, branch: @config.provider_version_branch,
          tags: @config.provider_version_tags, "build-url": @config.provider_build_uri }.compact
      end

      # What the suite does at each state and for each message, in the pact gem's order.
      def handlers(run)
        all = Pact.configuration
        run.on_state("state-setup", &all.before_provider_state_proc) if all.before_provider_state_proc
        @config.states.each_value { |state| state(run, state) }
        run.on_state("state-teardown", &all.after_provider_state_proc) if all.after_provider_state_proc
        @config.message_handlers.each do |description, handler|
          run.on_message(description) { |request, expected_type| message(handler, request, expected_type) }
        end
      end

      def state(run, state)
        before = @config.before_state if state.hooks?
        after = @config.after_state if state.hooks?
        run.on_state("state-setup", state.name) do |name, params|
          before&.call(name, params)
          state.setup_proc&.call(params)
        end
        run.on_state("state-teardown", state.name) do |name, params|
          state.teardown_proc&.call(params)
          after&.call(name, params)
        end
      end

      # The body and the metadata a handler answers. A String is the message's octets, of the type the pact
      # expects unless the handler names another. Anything else is JSON.
      def message(handler, request, expected_type)
        body, metadata = handler.call(request["providerStates"]&.first || {})
        # Text, which is what a broker has of a key or a header with no value.
        metadata = (metadata || {}).transform_values { |value| value.nil? ? "" : value }
        named = metadata.values_at(:content_type, :contentType, "contentType").find { |type| type&.!= "" }
        body, type = if body.is_a?(String)
                       [body.b, expected_type || "application/protobuf"]
                     else
                       [body.to_json, "application/json"]
                     end
        PactJanus::ProducedMessage.new(body:, content_type: named || type, metadata:)
      end
    end
  end
end
