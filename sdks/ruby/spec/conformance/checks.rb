# frozen_string_literal: true

require "json"

module Conformance
  # Comparing what a run did with what its case expects. An includer has the case's +@expected+, the
  # +@failures+ to add to, and the +@engine+ the case scripts, or +nil+ for the real one.
  module Checks
    private

    def differ(what, expected, actual)
      @failures << "#{what}\n  expected: #{JSON.generate(expected)}\n  actual:   #{JSON.generate(actual)}"
    end

    def same(what, expected, actual) = expected == actual || differ(what, expected, actual)

    def subset?(expected, actual)
      return expected == actual unless expected.is_a?(Hash) && actual.is_a?(Hash)

      expected.all? { |name, value| actual.key?(name) && subset?(value, actual[name]) }
    end

    # What the scripted engine was sent, and whether it was ended.
    def check_engine
      return unless @engine

      same("the operations sent differ", @expected["ops"], @engine.ops) if @expected.key?("ops")
      (@expected["frames"] || {}).each do |op, body|
        sent = @engine.body_of(op)
        differ("the '#{op}' frame's body does not have", body, sent) unless subset?(body, sent)
      end
      return unless @expected.key?("engine-closed")

      same("whether the engine was ended", @expected["engine-closed"], @engine.closed?)
    end
  end
end
