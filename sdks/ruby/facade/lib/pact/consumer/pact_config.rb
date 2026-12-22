# frozen_string_literal: true

module Pact
  module Consumer
    # What a suite said of the consumer and provider its tests are about, by kind of interaction.
    module PactConfig
      NOT_PORTED = {
        grpc: "S6.1b6c", plugin_sync_message: "S6.1b6c", plugin_async_message: "S6.1b6c",
        plugin_http: "S6.1b6c"
      }.freeze

      def self.new(transport_type, consumer_name:, provider_name:, opts: {})
        case transport_type
        when :http then return Http.new(consumer_name:, provider_name:, opts:)
        when :message then return Message.new(consumer_name:, provider_name:, opts:)
        end

        item = NOT_PORTED.fetch(transport_type) do
          raise ArgumentError, "unknown transport_type: #{transport_type}"
        end
        raise NotPortedError, "has_#{transport_type}_pact_between is not in pact_janus_facade yet " \
                              "(staged plan #{item}): keep this suite on the pact gem until it is"
      end

      class Base
        attr_reader :consumer_name, :provider_name, :pact_dir, :log_level

        def initialize(consumer_name:, provider_name:, opts: {})
          @consumer_name = consumer_name
          @provider_name = provider_name
          @pact_dir = opts[:pact_dir] || (defined?(Rails) ? Rails.root.join("../pacts").to_s : "pacts")
          @log_level = opts[:log_level]
        end

        private

        def session(specification)
          PactJanus::PactSession.new(consumer: consumer_name, provider: provider_name, log_level:,
                                     specification:, contract_dir: pact_dir)
        end
      end

      class Http < Base
        attr_reader :mock_host, :mock_port, :pact_specification
        # The interactions built since the last test that served some.
        attr_accessor :pact_handle

        def initialize(consumer_name:, provider_name:, opts: {})
          super
          @mock_host = opts[:mock_host] || "127.0.0.1"
          @mock_port = opts[:mock_port] || 0
          @pact_specification = get_pact_specification(opts)
          reset_pact
        end

        def new_interaction(description = nil) = HttpInteractionBuilder.new(self, description:)
        def reset_pact = @pact_handle = []

        # The specification whose pact the calls build. The engine builds none older than V2's, which writes
        # each matcher as V1's does here.
        def get_pact_specification(opts)
          asked = (opts[:pact_specification] || "V4").to_s
          unless asked.match?(/\Av?[1-4](\.\d+){0,2}\z/i)
            raise ArgumentError, "Invalid pact specification version format \n " \
                                 "Valid versions are 1, 1.1, 2, 3, 4. Default is V4 \n " \
                                 "V prefix is optional, and case insensitive"
          end

          "V#{[asked[/\d/].to_i, 2].max}"
        end

        # Serves every interaction built since the last, while the block runs, and then forgets them: a test
        # that failed leaves none for the next. Answers what the block did. +about+ names the test.
        def serve(about, &test)
          address = { host: mock_host, port: mock_port }
          came_to = session(pact_specification).run(pact_handle, address) do |url|
            test.call(MockServer.at(url, mock_host))
          end
          if came_to.problems.any?
            raise HttpInteractionBuilder::InteractionMismatchesError.new(about, came_to.problems),
                  cause: came_to.raised
          end
          raise came_to.raised if came_to.raised

          came_to.answer
        ensure
          reset_pact
        end
      end

      class Message < Base
        def new_interaction(description = nil) = MessageInteractionBuilder.new(self, description:)

        # Hands the block the message the interaction describes, and answers what the block does.
        def hand(interaction, &)
          came_to = session("V4").hand(interaction, &)
          raise came_to.raised if came_to.raised

          came_to.answer
        end
      end
    end
  end
end
