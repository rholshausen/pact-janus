# frozen_string_literal: true

module Pact
  module Consumer
    # Builds one message, as the +pact_ffi+ calls the pact gem makes to build it.
    class MessageInteractionBuilder
      include References

      META_CONTENT_TYPE_HEADER = "contentType"
      JSON_CONTENT_TYPE = "application/json"

      class InteractionBuilderError < Pact::Error; end

      # What describes a message through a plugin, which this facade does not have yet.
      %i[with_proto_class with_pact_protobuf_plugin_version with_proto_contents with_plugin
         with_plugin_contents].each do |call|
        define_method(call) do |*, **|
          raise NotPortedError, "#{call} is not in pact_janus_facade yet (staged plan S6.1b6c): " \
                                "keep this test on the pact gem until it is"
        end
      end

      def initialize(pact_config, description: nil)
        @pact_config = pact_config
        @description = description
        @states = []
        @meta = {}
        @headers = {}
      end

      # A state's parameters are recorded as given. The pact gem recorded each as text, added the message's
      # +contentType+ to them, and kept only the last state.
      def given(provider_state, metadata = {})
        @states << [provider_state, metadata || {}]
        self
      end

      def upon_receiving(description)
        @description = description
        self
      end

      # The pact gem recorded a list with no matcher around it as {}. Here it is the list.
      def with_json_contents(contents)
        @json_contents = InteractionContents.basic(contents).value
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
        unless @json_contents.is_a?(Hash) || @json_contents.is_a?(Array)
          raise InteractionBuilderError, "invalid request format, should be a hash"
        end
        return unless @description.to_s.strip.empty?

        raise InteractionBuilderError, "description is required for message interactions, " \
                                       "please set one with #upon_receiving"
      end

      # Runs the block, given the message's payload, read as JSON, and its metadata, whose +headers+ are the
      # headers, and answers what the block does. Raises what the block raised, with nothing recorded.
      def execute
        raise InteractionBuilderError, "interaction is designed to be used one-time only" if @used

        @used = true
        validate!
        @pact_config.hand(PactJanus::PactSession::Interaction.new(@description, steps)) do |message|
          yield(message.json, handed(message.metadata))
        end
      end

      def build_interaction_json = JSON.generate(@json_contents)

      private

      def steps
        # The body sets the metadata's +contentType+, so the metadata a test gives comes after it.
        [{ call: "new_async_message", description: @description },
         *@states.map { |state, params| given_step(state, params) },
         { call: "with_body", part: "request", content_type: JSON_CONTENT_TYPE,
           body: build_interaction_json },
         *@meta.merge(@headers).map do |name, value|
           { call: "message_with_metadata_v2", name: name.to_s, value: JSON.generate(value) }
         end]
      end

      def given_step(state, params)
        return { call: "given", description: state } if params.empty?

        { call: "given_with_params", description: state, params: }
      end

      # The served metadata as the pact gem hands it over: the headers apart from the rest.
      def handed(served)
        served.slice(META_CONTENT_TYPE_HEADER, *@meta.keys.map(&:to_s))
              .merge("headers" => served.slice(*@headers.keys.map(&:to_s)))
      end
    end
  end
end
