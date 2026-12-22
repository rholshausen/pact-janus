# frozen_string_literal: true

module Pact
  module Consumer
    # +reference+, on every builder.
    module References
      # Accepted, with no effect: a contract records no references.
      def reference(group, name, value)
        { group:, name:, value: }.each do |what, given|
          raise self.class::InteractionBuilderError, "#{what} is required" if given.to_s.strip.empty?
        end
        (@references ||= []) << [group, name, value]
        self
      end
    end
  end
end
