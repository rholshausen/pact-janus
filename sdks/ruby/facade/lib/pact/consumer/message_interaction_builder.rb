# frozen_string_literal: true

module Pact
  module Consumer
    # Builds one message, as the +pact_ffi+ calls the pact gem makes to build it.
    class MessageInteractionBuilder
      include Builder
      include Described
      include Pluggable

      META_CONTENT_TYPE_HEADER = "contentType"
      JSON_CONTENT_TYPE = "application/json"
      PROTO_CONTENT_TYPE = "application/protobuf"
      PROTOBUF_PLUGIN_NAME = Protobuf::PLUGIN_NAME
      PROTOBUF_PLUGIN_VERSION = Protobuf::PLUGIN_VERSION

      def initialize(pact_config, description: nil)
        @pact_config = pact_config
        @description = description
        @meta = {}
        @headers = {}
      end

      # The pact gem recorded a list with no matcher around it as {}. Here it is the list.
      def with_json_contents(contents)
        @json_contents = InteractionContents.basic(contents).value
        self
      end

      # The message is +message_class_name+, of the file at +proto_path+, whose imports are found under
      # +include_dirs+.
      def with_proto_class(proto_path, message_class_name, include_dirs = [])
        file = Protobuf.file(proto_path, include_dirs) { |message| refuse(message) }
        @proto = { **file, "pact:message-type": message_class_name, "pact:content-type": PROTO_CONTENT_TYPE }
        self
      end

      def with_pact_protobuf_plugin_version(version)
        required(version:)
        @proto_plugin_version = version
        self
      end

      def with_proto_contents(contents_hash)
        @proto_contents = InteractionContents.plugin(contents_hash)
        self
      end

      # The contents of a plugin that has no mock, +avro+ say, as {#with_plugin}'s plugin defines them.
      def with_plugin_contents(content_type, contents_hash)
        required(content_type:)
        @plugin_content_type = content_type
        @plugin_contents = InteractionContents.plugin(contents_hash)
        self
      end

      # Replaces what an earlier call gave, as {#with_headers} does.
      def with_metadata(meta_hash)
        @meta = InteractionContents.basic(meta_hash)
        self
      end

      def with_headers(headers_hash)
        @headers = InteractionContents.basic(headers_hash)
        self
      end

      def with_header(key, value)
        @headers = @headers.merge(key => InteractionContents.basic(value).value)
        self
      end

      def validate!
        contents = @plugin_contents || @proto_contents || @json_contents
        if @plugin_contents
          using_plugin
        elsif @proto_contents && !@proto
          refuse("proto_path / proto_message are not defined, please set ones with #with_proto_class")
        end
        unless contents.is_a?(Hash) || (contents.is_a?(Array) && contents.equal?(@json_contents))
          refuse("invalid request format, should be a hash")
        end
        return unless blank?(@description)

        refuse("description is required for message interactions, please set one with #upon_receiving")
      end

      # Runs the block, and answers what it does. It is given the message's payload, which is JSON read or a
      # plugin's octets, and its metadata, whose +headers+ are the headers. Raises what the block raised, with
      # nothing recorded.
      def execute
        once
        validate!
        @pact_config.hand(PactJanus::PactSession::Interaction.new(@description, steps)) do |message|
          yield(plugin? ? message.body : message.json, handed(message.metadata))
        end
      end

      def build_interaction_json
        JSON.generate(if @plugin_contents
                        { "pact:content-type": @plugin_content_type, **named(@plugin_contents) }
                      elsif @proto_contents
                        { **@proto, **named(@proto_contents) }
                      else
                        @json_contents
                      end)
      end

      private

      def plugin? = @plugin_contents || @proto_contents
      def named(contents) = contents.to_h.transform_keys(&:to_sym)

      def steps
        # The body sets the metadata's +contentType+, so the metadata a test gives comes after it.
        [{ call: "new_async_message", description: @description },
         *states, *contents_steps,
         *@meta.merge(@headers).map do |name, value|
           { call: "message_with_metadata_v2", name: name.to_s, value: JSON.generate(value) }
         end]
      end

      def contents_steps
        contents = build_interaction_json
        unless plugin?
          return [{ call: "with_body", part: "request", content_type: JSON_CONTENT_TYPE, body: contents }]
        end

        return [using_plugin, plugin_contents("request", @plugin_content_type, contents)] if @plugin_contents

        [using_plugin(PROTOBUF_PLUGIN_NAME, @proto_plugin_version || PROTOBUF_PLUGIN_VERSION),
         plugin_contents("request", PROTO_CONTENT_TYPE, contents)]
      end

      # The served metadata as the pact gem hands it over: the headers apart from the rest.
      def handed(served)
        served.slice(META_CONTENT_TYPE_HEADER, *@meta.keys.map(&:to_s))
              .merge("headers" => served.slice(*@headers.keys.map(&:to_s)))
      end
    end
  end
end
