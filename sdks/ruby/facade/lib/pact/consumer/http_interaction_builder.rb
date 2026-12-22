# frozen_string_literal: true

module Pact
  module Consumer
    # Builds one HTTP interaction, as the +pact_ffi+ calls the pact gem makes to build it.
    class HttpInteractionBuilder
      include Builder

      def initialize(pact_config, description: nil)
        @pact_config = pact_config
        @interaction = PactJanus::PactSession::Interaction.new("", [])
        queue
        upon_receiving(description) if description
      end

      def given(provider_state, metadata = {}) = step(**given_step(provider_state, metadata))

      def upon_receiving(description)
        @interaction.description = description
        step(call: "upon_receiving", description:)
      end

      # +query+ is a Hash, or a list of them, which may name a parameter more than once.
      def with_request(method: nil, path: nil, query: {}, headers: {}, body: nil)
        step(call: "with_request", method: method.to_s, path: value(path))
        seen = Hash.new(-1)
        [query].flatten(1).each do |parameters|
          parameters.each do |name, given|
            # A list is the parameter's values.
            (given.is_a?(Array) ? given : [given]).each do |one|
              step(call: "with_query_parameter", name: name.to_s, index: seen[name.to_s] += 1,
                   value: value(one))
            end
          end
        end
        part("request", headers, body)
      end

      def will_respond_with(status: nil, headers: {}, body: nil)
        step(call: "response_status_v2", status: Integer(status).to_s)
        part("response", headers, body)
      end

      # Runs the block, given the {MockServer}, against a mock that serves this interaction, and answers what
      # the block does. Raises {InteractionMismatchesError}, or what the block raised.
      def execute(&)
        once
        @pact_config.serve_all(self.class::InteractionMismatchesError, &)
      end

      private

      # Served with every other the example builds, by the one that is executed.
      def queue = (@pact_config.pact_handle ||= []) << @interaction

      def part(part, headers, body)
        headers.each do |name, given|
          step(call: "with_header_v2", part:, name: name.to_s, index: 0, value: value(given))
        end
        body ? body(part, content_type(headers), body) : self
      end

      def body(part, content_type, given)
        # The pact gem wraps a list with no matcher around it as { "value": [...] }. Here it is a list.
        contents = InteractionContents.basic(given).value
        step(call: "with_body", part:, content_type:,
             body: contents.is_a?(String) ? contents : JSON.generate(contents))
      end

      # The type a body is read as. The pact gem calls every body JSON, whatever its header says.
      def content_type(headers)
        said = headers.find { |name, _| name.to_s.casecmp?("content-type") }&.last
        said.is_a?(String) ? said : "application/json"
      end

      # A value as the FFI takes one: text, or integration JSON.
      def value(given)
        written = InteractionContents.basic(given).value
        return written if written.is_a?(String)

        JSON.generate(written.is_a?(Array) ? { value: written } : written)
      end

      def step(**step)
        @interaction.steps << step
        self
      end
    end
  end
end
