# frozen_string_literal: true

module Pact
  module Provider
    # A +provider_state+ block, which is run as this object's own.
    class ProviderStateConfiguration
      class ProviderStateConfigurationError < Pact::Error; end

      attr_reader :name, :opts, :setup_proc, :teardown_proc

      def initialize(name, opts: {})
        @name = name
        @opts = opts
      end

      def set_up(&block) = @setup_proc = block
      def tear_down(&block) = @teardown_proc = block

      # Whether the suite's +before_state_setup+ and +after_state_teardown+ are run for it.
      def hooks? = !opts[:skip_hooks]

      def validate!
        return if setup_proc || teardown_proc

        raise ProviderStateConfigurationError,
              "no hooks configured for state #{name}: \"provider_state\" declaration only needed if " \
              "setup/teardown hooks are used for that state. Please add hooks or remove " \
              "\"provider_state\" declaration"
      end
    end
  end
end
