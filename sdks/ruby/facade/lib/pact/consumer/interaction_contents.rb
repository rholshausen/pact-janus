# frozen_string_literal: true

module Pact
  module Consumer
    # What a test described, with each matcher and generator in it written out.
    class InteractionContents < Hash
      BASIC_FORMAT = :basic
      PLUGIN_FORMAT = :plugin

      attr_reader :format

      def self.basic(contents) = new(contents, BASIC_FORMAT)
      def self.plugin(contents) = new(contents, PLUGIN_FORMAT)

      def initialize(contents, format)
        super()
        written = write(contents, format)
        written.is_a?(Hash) ? update(written) : @value = written
        @format = format
      end

      # The contents themselves when they are no Hash, a scalar body say.
      def value = defined?(@value) ? @value : self

      private

      def write(contents, format)
        case contents
        when Matchers::Base, Generators::Base
          format == PLUGIN_FORMAT ? contents.as_plugin : contents.as_basic
        when Array then contents.map { |value| write(value, format) }
        when Hash then contents.transform_values { |value| write(value, format) }
        else contents
        end
      end
    end
  end
end
