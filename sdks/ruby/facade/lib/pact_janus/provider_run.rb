# frozen_string_literal: true

require_relative "levelled_log"

module PactJanus
  # One run of the SDK's verifier for a provider's tests written with the pact gem (ADR 0143): with every way
  # the provider is reached given whole, and handlers called as that gem calls them.
  # @api private
  class ProviderRun < Verifier
    # +transports+ are the target's bindings, and +source+ is one of +pacts+, +broker+ and +urls+.
    def initialize(transports:, options:, log_level: nil, logger: nil, **source)
      super(provider_url: nil, options:, **source)
      @transports = transports
      @log = LevelledLog.new(log_level, logger)
      @leaks = []
    end

    # What went wrong tearing states down, which the engine warns of, since the provider had answered by then.
    # The pact gem fails its test for one.
    attr_reader :leaks

    # Calls the block at +point+ with the name and the parameters of the state +name+, or of every state when
    # it is +nil+. What the block returns is not the state's values, as in the pact gem.
    def on_state(point, name = nil, &block)
      entry = { "name" => named(point), "when" => ({ "state" => name } if name) }.compact
      handle(point, entry) do |context|
        teardown = point == "state-teardown"
        run = lambda do |params|
          state = context.dig("state", "name")
          _, raised = Blocks.outcome { block.call(state, params) }
          next unless raised

          @leaks << "the provider state \"#{state}\" was not torn down: #{raised.message}" if teardown
          raise raised
        end
        state_result(run, context)
      end
    end

    # Calls the block for the message +description+, with the request for it and the type it is expected to
    # be. It returns a {ProducedMessage}.
    def on_message(description, &block)
      entry = { "name" => named("message"), "when" => { "interaction" => description },
                "changes" => ["parts"] }
      handle("produce-message", entry) do |context|
        expected_type = context.dig("interaction", "pact-message", "content-type")
        message_result(->(request) { block.call(request, expected_type) }, context)
      end
    end

    private

    def target(config, loopback) = super.merge(transports: @transports)
  end
end
