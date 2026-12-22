# frozen_string_literal: true

module Pact
  module Consumer
    # What a suite said of the consumer and provider its tests are about, by kind of interaction.
    module PactConfig
      def self.new(transport_type, consumer_name:, provider_name:, opts: {})
        config = { http: Http, message: Message, grpc: Grpc, plugin_http: PluginHttp,
                   plugin_sync_message: PluginSyncMessage, plugin_async_message: PluginAsyncMessage }
        config.fetch(transport_type) { raise ArgumentError, "unknown transport_type: #{transport_type}" }
              .new(consumer_name:, provider_name:, opts:)
      end

      class Base
        attr_reader :consumer_name, :provider_name, :pact_dir, :log_level

        def initialize(consumer_name:, provider_name:, opts: {})
          @consumer_name = consumer_name
          @provider_name = provider_name
          @pact_dir = opts[:pact_dir] || (defined?(Rails) ? Rails.root.join("../pacts").to_s : "pacts")
          @log_level = opts[:log_level]
        end

        # Forgets what an example built, which only an HTTP suite's configuration keeps.
        def reset_pact = nil

        private

        def session(specification)
          PactJanus::PactSession.new(consumer: consumer_name, provider: provider_name, log_level:,
                                     specification:, contract_dir: pact_dir)
        end
      end

      # The configuration of a suite whose tests are served by a mock.
      class Served < Base
        PORT = 0

        attr_reader :mock_host, :mock_port

        def initialize(consumer_name:, provider_name:, opts: {})
          super
          @mock_host = opts[:mock_host] || "127.0.0.1"
          @mock_port = opts[:mock_port] || self.class::PORT
        end

        def new_interaction(description = nil) = self.class::BUILDER.new(self, description:)

        # Serves +interactions+ while the block runs, given the {MockServer}, and answers what the block did.
        # Raises what the mock found wanting as a +mismatches+, or what the block raised.
        def serve(interactions, mismatches, transport: MockServer::TRANSPORT_HTTP, specification: "V4", &test)
          address = { host: mock_host, port: mock_port }
          came_to = session(specification).run(interactions, transport, address) do |port|
            test.call(MockServer.new(host: mock_host, port:, transport:))
          end
          if came_to.problems.any?
            about = defined?(RSpec) && RSpec.current_example&.description
            raise mismatches.new(about, came_to.problems), cause: came_to.raised
          end
          raise came_to.raised if came_to.raised

          came_to.answer
        end
      end

      class Http < Served
        BUILDER = HttpInteractionBuilder

        attr_reader :pact_specification
        # The interactions built since the last test that served some.
        attr_accessor :pact_handle

        def initialize(consumer_name:, provider_name:, opts: {})
          super
          @pact_specification = get_pact_specification(opts)
          reset_pact
        end

        def reset_pact = @pact_handle = []

        # Serves every interaction built since the last, and then forgets them: a test that failed leaves none
        # for the next.
        def serve_all(mismatches, &)
          serve(pact_handle, mismatches, specification: pact_specification, &)
        ensure
          reset_pact
        end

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
      end

      class PluginHttp < Served
        BUILDER = PluginHttpInteractionBuilder
      end

      class PluginSyncMessage < Served
        BUILDER = PluginSyncMessageInteractionBuilder
      end

      class PluginAsyncMessage < Served
        BUILDER = PluginAsyncMessageInteractionBuilder
      end

      class Grpc < Served
        BUILDER = GrpcInteractionBuilder
        PORT = 3009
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
