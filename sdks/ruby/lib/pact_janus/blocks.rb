# frozen_string_literal: true

require "timeout"

module PactJanus
  # How a test's block is run, whichever framework the test is written in: what it raises is its failure, and
  # it is told apart from what is not one.
  # @api private
  module Blocks
    # What is no failure of the block's: the process ending, and a Timeout around the test. An assertion is
    # any other Exception, since RSpec's and Minitest's are not StandardErrors.
    ENDINGS = [NoMemoryError, SignalException, SystemExit,
               (Timeout::ExitException if defined?(Timeout::ExitException))].compact.freeze

    module_function

    # What the block answered and +nil+, or +nil+ and what it raised.
    def outcome(&)
      [raising(&), nil]
    rescue Exception => e # rubocop:disable Lint/RescueException
      raise if ENDINGS.any? { |ending| e.is_a?(ending) } || skip?(e)

      [nil, e]
    end

    # A test skipped from inside a block is skipped: neither framework calls that a failure.
    def skip?(error)
      (defined?(::RSpec::Core::Pending) && error.is_a?(::RSpec::Core::Pending::SkipDeclaredInExample)) ||
        (defined?(::Minitest::Skip) && error.is_a?(::Minitest::Skip))
    end

    # Runs the block, with a failed expectation of RSpec's raised when the block ends. Under
    # +aggregate_failures+, which a suite may turn on for every example, one is held until the example ends,
    # and the engine would by then have been told that the block passed.
    def raising
      support = defined?(::RSpec::Support) && defined?(::RSpec::Matchers) && ::RSpec::Support
      return yield if !support || support.failure_notifier == support::DEFAULT_FAILURE_NOTIFIER

      answer = nil
      support.with_failure_notifier(support::DEFAULT_FAILURE_NOTIFIER) do
        Object.new.extend(::RSpec::Matchers).aggregate_failures { answer = yield }
      end
      answer
    end
  end
  private_constant :Blocks
end
