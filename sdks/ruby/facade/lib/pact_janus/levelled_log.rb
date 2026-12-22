# frozen_string_literal: true

module PactJanus
  # The SDK's log, with the engine told to log as much as a suite's +log_level+ asks for, and what a
  # conversion lost left out when that is no more than errors.
  # @api private
  class LevelledLog < Log
    def initialize(level, logger = nil)
      super(logger)
      @level = level
    end

    def warn(text) = %w[error off].include?(@level.to_s) || super

    private

    def level = @level ? @level.to_s : super
  end
  private_constant :LevelledLog
end
