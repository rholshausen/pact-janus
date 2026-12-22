# frozen_string_literal: true

module Pact
  module Consumer
    # An HTTP interaction whose bodies are a plugin's, by their +content-type+ header. The pact gem recorded
    # that header, the method, the path and what the plugin made of each body, and nothing else that the test
    # said: no status, query or other header, and no body that no plugin claims.
    class PluginHttpInteractionBuilder < HttpInteractionBuilder
      include Pluggable

      # First of the calls, wherever the test makes it: a plugin is asked about a body as the body is given.
      def with_plugin(...)
        super
        @interaction.steps.delete_if { |step| step[:call] == "using_plugin" }.unshift(using_plugin)
        self
      end

      # Accepted, with no effect, as in the pact gem: a body's type is its header's, and what a plugin reads
      # beside a body is written in the body.
      def with_content_type(_content_type) = self
      def with_plugin_metadata(_meta_hash) = self

      # The interaction is HTTP's, so its mock is the engine's.
      def with_transport(transport)
        return self if transport.nil? || transport == MockServer::TRANSPORT_HTTP

        refuse("an HTTP interaction is served over http, and not '#{transport}'")
      end

      def execute(&)
        once
        using_plugin
        @pact_config.serve([@interaction], InteractionMismatchesError, &)
      end

      private

      # Its test serves it alone.
      def queue = nil

      def content_type(headers)
        return super if headers.any? { |name, _| name.to_s.casecmp?("content-type") }

        refuse("a body needs a content-type header, which says what reads it")
      end

      # What is JSON is no plugin's, and is written as every other builder writes it.
      def body(part, content_type, given)
        return super if content_type.match?(%r{\Aapplication/(?:[^;]*\+)?json\b}i)

        step(**plugin_contents(part, content_type, JSON.generate(InteractionContents.plugin(given).value)))
      end
    end
  end
end
