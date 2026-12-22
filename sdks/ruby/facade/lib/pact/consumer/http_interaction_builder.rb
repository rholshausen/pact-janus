# frozen_string_literal: true

module Pact
  module Consumer
    # Builds one HTTP interaction, as the +pact_ffi+ calls the pact gem makes to build it.
    class HttpInteractionBuilder
      # The mock was sent something other than what the test described, or not sent it.
      class InteractionMismatchesError < Pact::Error
        def initialize(about, problems)
          super(["#{about} has mismatches:", *problems.map { |problem| "  #{problem}" }].join("\n").lstrip)
        end
      end

      class InteractionBuilderError < Pact::Error; end

      def initialize(pact_config, description: nil)
        @pact_config = pact_config
        @references = []
        @interaction = PactJanus::PactSession::Interaction.new("", [])
        (pact_config.pact_handle ||= []) << @interaction
        upon_receiving(description) if description
      end

      def given(provider_state, metadata = {})
        return step("given", description: provider_state) if metadata.nil? || metadata.empty?

        step("given_with_params", description: provider_state, params: metadata)
      end

      def upon_receiving(description)
        @interaction.description = description
        step("upon_receiving", description:)
      end

      # +query+ is a Hash, or a list of them, which may name a parameter more than once.
      def with_request(method: nil, path: nil, query: {}, headers: {}, body: nil)
        step("with_request", method: method.to_s, path: value(path))
        seen = Hash.new(-1)
        [query].flatten(1).each do |parameters|
          parameters.each do |name, given|
            # A list is the parameter's values.
            (given.is_a?(Array) ? given : [given]).each do |one|
              step("with_query_parameter", name: name.to_s, index: seen[name.to_s] += 1, value: value(one))
            end
          end
        end
        part("request", headers, body)
      end

      # Accepted, with no effect: a contract records no references.
      def reference(group, name, value)
        { group:, name:, value: }.each do |what, given|
          raise InteractionBuilderError, "#{what} is required" if given.to_s.strip.empty?
        end
        @references << [group, name, value]
        self
      end

      def will_respond_with(status: nil, headers: {}, body: nil)
        step("response_status_v2", status: Integer(status).to_s)
        part("response", headers, body)
      end

      # Runs the block, given the {MockServer}, against a mock that serves this interaction, and answers what
      # the block does. Raises {InteractionMismatchesError}, or what the block raised.
      def execute(&)
        raise InteractionBuilderError, "interaction is designed to be used one-time only" if @used

        @used = true
        @pact_config.serve(defined?(RSpec) && RSpec.current_example&.description, &)
      end

      private

      def part(part, headers, body)
        headers.each do |name, given|
          step("with_header_v2", part:, name: name.to_s, index: 0, value: value(given))
        end
        return self unless body

        # The pact gem wraps a list with no matcher around it as { "value": [...] }. Here it is a list.
        contents = InteractionContents.basic(body).value
        step("with_body", part:, content_type: content_type(headers),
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

      def step(call, **arguments)
        @interaction.steps << { call:, **arguments }
        self
      end
    end
  end
end
