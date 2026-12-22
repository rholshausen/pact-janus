# frozen_string_literal: true

module Pact
  module Matchers
    module V3
      class Each < Base
        def initialize(template, min)
          refuse("#{min} should be greater than 0") if min && min < 1

          size = min || 1
          examples = template.is_a?(Array) ? template : [template] * size
          refuse("#{min} is invalid: template size is #{examples.size}") unless examples.size == size

          super(spec_version: PACT_SPEC_V3, kind: "type", template: examples, opts: { min: size })
        end

        def as_plugin
          example = @template.first
          return "eachValue(matching(#{@kind}, #{primitive(example)}))" unless example.is_a?(Hash)

          { "pact:match" => "eachValue(matching($'SAMPLE'))", "SAMPLE" => serialize(example, :plugin) }
        end
      end
    end

    module V4
      # What the matchers of a Hash's keys or values share: the matchers each is held to.
      class Ruled < Base
        private

        def check_rules(rules)
          refuse("#{rules} should be an Array") unless rules.is_a?(Array)
          refuse("#{rules} should be instances of Pact::Matchers::Base") unless rules.all?(Base)
        end

        def check_any(rules) = rules.empty? && refuse("#{rules} size should be greater than 0")
        def check_hash(template) = template.is_a?(Hash) || refuse("#{template} should be a Hash")
      end

      class EachKey < Ruled
        def initialize(key_matchers, template)
          check_hash(template)
          check_rules(key_matchers)
          check_any(key_matchers)
          super(spec_version: PACT_SPEC_V4, kind: "each-key", template:, opts: { rules: key_matchers })
        end

        def as_plugin = @opts[:rules].map { |matcher| "eachKey(#{matcher.as_plugin})" }.join(", ")
      end

      class EachValue < Ruled
        def initialize(value_matchers, template)
          check_rules(value_matchers)
          check_any(value_matchers)
          super(spec_version: PACT_SPEC_V4, kind: "each-value", template:, opts: { rules: value_matchers })
        end

        def as_plugin
          unless @template.is_a?(Hash)
            return @opts[:rules].map { |matcher| "eachValue(#{matcher.as_plugin})" }.join(", ")
          end

          { "pact:match" => "eachValue(matching($'SAMPLE'))", "SAMPLE" => serialize(@template, :plugin) }
        end
      end

      class EachKeyValue < Ruled
        def initialize(key_matchers, template)
          check_hash(template)
          check_rules(key_matchers)
          kind = [EachKey.new(key_matchers, {}), EachValue.new([V2::Type.new("")], {})]
          super(spec_version: PACT_SPEC_V4, kind:, template:)
        end

        def as_plugin
          refuse("each-key-value is not supported in plugin syntax. " \
                 "Use each / each_key / each_value matchers instead")
        end
      end
    end
  end
end
