# frozen_string_literal: true

module Pact
  module Consumer
    # What the mock found wanting in a test, under the name each builder has for it.
    class MismatchesError < Pact::Error
      def initialize(about, problems)
        super(["#{about} has mismatches:", *problems.map { |problem| "  #{problem}" }].join("\n").lstrip)
      end
    end

    # What every builder has. Each has an +InteractionBuilderError+ and an +InteractionMismatchesError+ of its
    # own, as the pact gem's do.
    module Builder
      def self.included(builder)
        builder.const_set(:InteractionBuilderError, Class.new(Pact::Error))
        builder.const_set(:InteractionMismatchesError, Class.new(MismatchesError))
      end

      # Accepted, with no effect: a contract records no references.
      def reference(group, name, value)
        required(group:, name:, value:)
        (@references ||= []) << [group, name, value]
        self
      end

      private

      def refuse(message) = raise(self.class::InteractionBuilderError, message)
      def blank?(given) = given.to_s.strip.empty?
      def required(**given) = given.each { |what, value| refuse("#{what} is required") if blank?(value) }

      def once
        refuse("interaction is designed to be used one-time only") if @used
        @used = true
      end

      def given_step(state, params)
        return { call: "given", description: state } if params.nil? || params.empty?

        { call: "given_with_params", description: state, params: }
      end
    end

    # What a builder that describes its interaction before it makes any call has.
    module Described
      # A state's parameters are recorded as given. The pact gem recorded each as text, and kept only the last
      # state.
      def given(provider_state, metadata = {})
        (@states ||= []) << given_step(provider_state, metadata)
        self
      end

      def upon_receiving(description)
        @description = description
        self
      end

      private

      def states = @states || []
    end

    # What a builder whose contents are a plugin's has. The engine asks the plugin, through
    # +janus-plugin-bridge+ (ADR 0116), once the test is executed.
    module Pluggable
      # The newest version installed that is no older than +plugin_version+ is loaded, as the pact gem has it.
      def with_plugin(plugin_name, plugin_version)
        required(plugin_name:, plugin_version:)
        @plugin_name = plugin_name
        @plugin_version = plugin_version
        self
      end

      private

      def using_plugin(plugin = @plugin_name, version = @plugin_version)
        refuse("plugin is not defined, please set one with #with_plugin") unless plugin
        { call: "using_plugin", plugin:, version: }
      end

      def plugin_contents(part, content_type, contents)
        { call: "interaction_contents", part:, content_type:, contents: }
      end
    end
  end
end
