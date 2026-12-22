# frozen_string_literal: true

module Pact
  module Matchers
    module V1
      class Equality < Base
        def initialize(template) = super(spec_version: PACT_SPEC_V1, kind: "equality", template:)
        def as_plugin = "matching(equalTo, #{primitive(@template)})"
      end
    end

    module V2
      class Regex < Base
        def initialize(regex, template)
          refuse("#{regex} should be an instance of Regexp") unless regex.is_a?(Regexp)
          unless template.is_a?(String) || template.is_a?(Array)
            refuse("#{template} should be an instance of String or Array")
          end
          if template.is_a?(Array) && !template.all?(String)
            refuse("#{template} array values should be strings")
          end

          super(spec_version: PACT_SPEC_V2, kind: "regex", template:, opts: { regex: regex.to_s })
        end
      end

      class Type < Base
        def initialize(template)
          case template
          when true, false, Numeric, String, Array, Hash
            super(spec_version: PACT_SPEC_V2, kind: "type", template:)
          else refuse("template is not a primitive")
          end
        end
      end
    end

    module V3
      class Include < Base
        def initialize(template)
          refuse("#{template} should be an instance of String") unless template.is_a?(String)
          super(spec_version: PACT_SPEC_V3, kind: "include", template:)
        end
      end

      class Boolean < Base
        def initialize(template)
          refuse("#{template} should be an instance of Boolean") unless [true, false].include?(template)
          super(spec_version: PACT_SPEC_V3, kind: "boolean", template:)
        end
      end

      class Integer < Base
        def initialize(template)
          refuse("#{template} should be an instance of Integer") unless template.is_a?(::Integer)
          super(spec_version: PACT_SPEC_V3, kind: "integer", template:)
        end
      end

      class Decimal < Base
        def initialize(template)
          refuse("#{template} should be an instance of Float") unless template.is_a?(Float)
          super(spec_version: PACT_SPEC_V3, kind: "decimal", template:)
        end
      end

      class Number < Base
        def initialize(template)
          refuse("#{template} should be an instance of Numeric") unless template.is_a?(Numeric)
          super(spec_version: PACT_SPEC_V3, kind: "number", template:)
        end
      end

      # What the date and time matchers share: a format, and an example written in it.
      class Formatted < Base
        def initialize(kind, format, template)
          refuse("#{template} should be an instance of String") unless template.is_a?(String)
          super(spec_version: PACT_SPEC_V3, kind:, template:, opts: { format: })
        end
      end

      class Date < Formatted
        def initialize(format, template) = super("date", format, template)
      end

      class DateTime < Formatted
        def initialize(format, template) = super("datetime", format, template)
      end

      class Time < Formatted
        def initialize(format, template) = super("time", format, template)
      end

      class Semver < Base
        def initialize(template = nil) = super(spec_version: PACT_SPEC_V3, kind: "semver", template:)

        def as_plugin
          refuse("template must be provided when calling as_plugin") if @template.to_s.strip.empty?
          "matching(semver, '#{@template}')"
        end
      end

      class ContentType < Base
        def initialize(content_type, template: nil)
          unless content_type.is_a?(String) && !content_type.empty?
            refuse("content_type must be a non-empty String")
          end
          super(spec_version: PACT_SPEC_V3, kind: "contentType", template: content_type,
                opts: { plugin_template: template }.compact)
        end

        def as_plugin = "matching(contentType, '#{@template}', '#{@opts[:plugin_template]}')"
      end

      class Null < Base
        def initialize = super(spec_version: PACT_SPEC_V3, kind: "null")
      end

      class Values < Base
        def initialize = super(spec_version: PACT_SPEC_V3, kind: "values")
      end
    end

    module V4
      class NotEmpty < Base
        def initialize(template = nil) = super(spec_version: PACT_SPEC_V4, kind: "notEmpty", template:)

        def as_plugin
          refuse("template must be provided when calling as_plugin") if @template.to_s.strip.empty?
          "notEmpty('#{@template}')"
        end
      end

      class StatusCode < Base
        def initialize(template = nil)
          super(spec_version: PACT_SPEC_V4, kind: "statusCode", opts: { "status" => template })
        end
      end
    end
  end
end
