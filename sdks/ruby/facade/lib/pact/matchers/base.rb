# frozen_string_literal: true

module Pact
  module Matchers
    # see https://github.com/pact-foundation/pact-reference/blob/master/rust/pact_ffi/IntegrationJson.md
    class Base
      attr_reader :spec_version, :kind, :template, :opts

      class MatcherInitializationError < Pact::Error; end

      def initialize(spec_version:, kind:, template: nil, opts: {})
        @spec_version = spec_version
        @kind = kind
        @template = template
        @opts = opts
      end

      def as_basic
        result = { "pact:matcher:type" => serialize(@kind, :basic) }
        result["status"] = serialize(@opts[:status], :basic) if @opts[:status]
        result["value"] = serialize(@template, :basic) unless @template.nil?
        result.merge(serialize(@opts, :basic))
      end

      def as_plugin
        said = [@kind]
        said << @opts.values.map { |value| primitive(value) }.join(",") if @opts.any?
        said << primitive(@template) unless @template.nil?
        "matching(#{said.join(", ")})"
      end

      private

      def refuse(problem) = raise(MatcherInitializationError, "#{self.class}: #{problem}")

      # The pact gem writes a generator inside a matcher as Ruby's inspection of it. Here it is one.
      def serialize(data, format)
        case data
        when Array then data.map { |value| serialize(value, format) }
        when Hash then data.transform_values { |value| serialize(value, format) }
        when Base then format == :plugin ? data.as_plugin : data.as_basic
        when Generators::Base then data.as_basic
        else data
        end
      end

      def primitive(value)
        case value
        when true, false, Numeric then value.to_s
        when String then "'#{value}'"
        else raise "#{value.class} is not a primitive"
        end
      end
    end
  end
end
