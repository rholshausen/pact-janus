# frozen_string_literal: true

module Pact
  module Consumer
    # What the builders of a message a plugin's own mock serves share (ADR 0117).
    module MockedMessage
      def self.included(builder) = [Builder, Described, Pluggable].each { |each| builder.include(each) }

      def initialize(pact_config, description: nil)
        @pact_config = pact_config
        @description = description
      end

      # Runs the block against the plugin's mock, and answers what the block does. The block is given +nil+,
      # where the pact gem gave the FFI's handle, and the {MockServer}. Raises an +InteractionMismatchesError+
      # with what the plugin found, or what the block raised.
      def execute
        once
        validate!
        # The pact gem recorded one with no description as "", which a contract does not have.
        @description = undescribed if blank?(@description)
        steps = [{ call: self.class::MESSAGE, description: @description }, using_plugin, *states,
                 plugin_contents("request", content_type, interaction_json),
                 { call: "create_mock_server_for_transport", transport: }]
        interaction = PactJanus::PactSession::Interaction.new(@description, steps)
        @pact_config.serve([interaction], self.class::InteractionMismatchesError, transport:) do |mock|
          yield(nil, mock)
        end
      end

      private

      def hash_of(what, given) = given.is_a?(Hash) || refuse("invalid #{what} format, should be a hash")
    end

    # The setters of a message whose plugin, type and transport the test names.
    module NamedTransport
      def with_content_type(content_type)
        @content_type = content_type
        self
      end

      # Members the plugin reads beside the contents, such as +pact:proto+.
      def with_plugin_metadata(meta_hash)
        @plugin_metadata = meta_hash
        self
      end

      def with_transport(transport)
        @transport = transport
        self
      end

      private

      attr_reader :content_type, :transport

      def undescribed = "a #{transport} message"

      def named!
        refuse("content_type is required, please set one with #with_content_type") if blank?(content_type)
        refuse("transport is required, please set one with #with_transport") if blank?(transport)
      end
    end

    # A request and the response to it.
    module RequestAndResponse
      def with_request(req_hash)
        @request = InteractionContents.plugin(req_hash)
        self
      end

      def will_respond_with(resp_hash)
        @response = InteractionContents.plugin(resp_hash)
        self
      end

      def will_respond_with_meta(meta_hash)
        @response_meta = InteractionContents.plugin(meta_hash)
        self
      end

      private

      def exchange
        { request: @request, response: @response, responseMetadata: @response_meta }.compact
      end

      def exchange!
        hash_of("request", @request)
        hash_of("response", @response || @response_meta)
      end
    end

    class PluginSyncMessageInteractionBuilder
      include MockedMessage
      include NamedTransport
      include RequestAndResponse

      MESSAGE = "new_sync_message_interaction"

      def interaction_json = JSON.generate(exchange.merge(@plugin_metadata || {}))

      def validate!
        exchange!
        named!
      end
    end

    class PluginAsyncMessageInteractionBuilder
      include MockedMessage
      include NamedTransport

      MESSAGE = "new_async_message"

      def with_contents(contents_hash)
        @contents = InteractionContents.plugin(contents_hash)
        self
      end

      # The pact gem recorded this text as the message, under +contents+, and asked the plugin nothing.
      def interaction_json = JSON.generate(@contents.merge(@plugin_metadata || {}))

      def validate!
        hash_of("contents", @contents)
        named!
      end
    end

    class GrpcInteractionBuilder
      include MockedMessage
      include RequestAndResponse

      MESSAGE = "new_sync_message_interaction"
      CONTENT_TYPE = "application/protobuf"
      GRPC_CONTENT_TYPE = "application/grpc"

      def initialize(pact_config, description: nil)
        super
        with_plugin(Protobuf::PLUGIN_NAME, Protobuf::PLUGIN_VERSION)
      end

      # +method+ is +Service/Method+, of the file at +proto_path+, whose imports are found under
      # +include_dirs+.
      def with_service(proto_path, method, include_dirs = [])
        refuse("invalid grpc method: cannot be blank") if blank?(method)
        if method.split("/").first(2).reject { |name| blank?(name) }.size < 2
          refuse("invalid grpc method: #{method}, should be like service/SomeMethod")
        end
        @service = Protobuf.file(proto_path, include_dirs) { |message| refuse(message) }
                           .merge("pact:proto-service": method.split("/").first(2).join("/"))
        self
      end

      def with_pact_protobuf_plugin_version(version)
        required(version:)
        with_plugin(Protobuf::PLUGIN_NAME, version)
      end

      def interaction_json = JSON.generate({ **@service, "pact:content-type": CONTENT_TYPE, **exchange })

      def validate!
        refuse("uninitialized service params, use #with_service to configure") unless @service
        exchange!
      end

      private

      private :with_plugin

      def undescribed = "a call to #{@service[:"pact:proto-service"]}"
      def content_type = GRPC_CONTENT_TYPE
      def transport = MockServer::TRANSPORT_GRPC
    end
  end
end
