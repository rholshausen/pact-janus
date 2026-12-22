# frozen_string_literal: true

module Pact
  # The generators an example calls. A mock fills each fresh in every reply, and a verifier in a request. The
  # example a contract records beside one is the same on every run, where the pact gem draws it at random or
  # from the clock: a contract that differs from the last run's cannot be merged with it (ADR 0142).
  module Generators
    def generate_random_int(min:, max:) = RandomIntGenerator.new(min:, max:)
    def generate_random_decimal(digits:) = RandomDecimalGenerator.new(digits:)
    def generate_random_hexadecimal(digits:) = RandomHexadecimalGenerator.new(digits:)
    def generate_random_string(size:) = RandomStringGenerator.new(size:)
    def generate_uuid(example: nil) = UuidGenerator.new(example:)
    def generate_date(format: nil, example: nil) = DateGenerator.new(format:, example:)
    def generate_time(format: nil) = TimeGenerator.new(format:)
    def generate_datetime(format: nil) = DateTimeGenerator.new(format:)
    def generate_random_boolean = RandomBooleanGenerator.new

    def generate_from_provider_state(expression:, example:)
      ProviderStateGenerator.new(expression:, example:).as_basic
    end

    def generate_mock_server_url(regex: nil, example: nil) = MockServerURLGenerator.new(regex:, example:)

    module Base
      def as_basic = raise(NotImplementedError, "Subclasses must implement the as_basic method")

      def as_plugin = raise(Error, "#{self.class} cannot be used in a plugin's contents")

      private

      def generated(generator, matcher, value, **options)
        { "pact:matcher:type" => matcher, "pact:generator:type" => generator,
          **options.transform_keys(&:to_s), "value" => value }
      end

      # The first +size+ characters of +alphabet+, over and over.
      def cycled(alphabet, size) = alphabet.each_char.cycle.first(size).join
    end

    class RandomIntGenerator
      include Base

      def initialize(min:, max:)
        @min = min
        @max = max
      end

      def as_basic = generated("RandomInt", "integer", @min, min: @min, max: @max)
    end

    class RandomDecimalGenerator
      include Base

      def initialize(digits:)
        @digits = digits
      end

      def as_basic
        generated("RandomDecimal", "decimal", "0.#{cycled("123456789", @digits)}".to_f, digits: @digits)
      end
    end

    class RandomHexadecimalGenerator
      include Base

      def initialize(digits:)
        @digits = digits
      end

      def as_basic
        generated("RandomHexadecimal", "decimal", cycled("0123456789", @digits), digits: @digits)
      end
    end

    class RandomStringGenerator
      include Base

      def initialize(size:, example: nil)
        @size = size
        @example = example
      end

      def as_basic
        generated("RandomString", "type", @example || cycled([*"a".."z"].join, @size), size: @size)
      end
    end

    class UuidGenerator
      include Base

      REGEX = "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"

      def initialize(example: nil)
        @example = example
        return if example.nil? || example.match?(/^#{REGEX}$/)

        raise ArgumentError,
              "regex: Example value '#{example}' does not match the UUID regular expression '#{REGEX}'"
      end

      def as_basic
        generated("Uuid", "regex", @example || "e1d01e04-3a2b-4eed-a4fb-54f5cd257338", regex: REGEX)
      end
    end

    class DateGenerator
      include Base

      # A Java date pattern's letters, as strftime spells a run of each: of one letter, of two and so on, the
      # last for any longer run.
      DIRECTIVES = {
        "y" => ["%y", "%y", "%y", "%Y"], "M" => ["%m", "%m", "%b", "%B"], "L" => ["%m", "%m", "%b", "%B"],
        "w" => ["%W"], "D" => ["%j"], "d" => ["%d"], "E" => ["%a", "%a", "%a", "%A"], "u" => ["%u"],
        "a" => ["%p"], "H" => ["%-H", "%H"], "k" => ["%H"], "K" => ["%-I", "%I"], "h" => ["%-I", "%I"],
        "m" => ["%-M", "%M"], "s" => ["%S"], "S" => ["%L"], "z" => ["%z"], "Z" => ["%z"], "X" => ["Z"]
      }.freeze

      # The moment every example is of.
      EXAMPLE = ::Time.utc(2000, 1, 31, 13, 45, 30)

      def initialize(format: nil, example: nil)
        @format = format || default_format
        @example = example || EXAMPLE.strftime(convert_from_java_simple_date_format(@format))
      end

      def as_basic = generated(type, matcher_type, @example, format: @format)
      def type = "Date"
      def matcher_type = "date"
      def default_format = "yyyy-MM-dd"

      def convert_from_java_simple_date_format(format)
        format.gsub(/'([^']*)'|([A-Za-z])\2*/) do |run|
          next ::Regexp.last_match(1) if run.start_with?("'")

          forms = DIRECTIVES[run[0]]
          forms ? forms[run.size - 1] || forms.last : run
        end
      end
    end

    # Time provides the time generator which will give the current time in the defined format
    class TimeGenerator < DateGenerator
      def type = "Time"
      def matcher_type = "time"
      def default_format = "HH:mm"
    end

    class DateTimeGenerator < DateGenerator
      def type = "DateTime"
      def matcher_type = "datetime"
      def default_format = "yyyy-MM-dd HH:mm"
    end

    class RandomBooleanGenerator
      include Base

      def initialize(example: nil)
        @example = example
      end

      def as_basic = generated("RandomBoolean", "boolean", @example.nil? || @example)
    end

    class ProviderStateGenerator
      include Base

      def initialize(expression:, example:)
        @expression = expression
        @value = example
      end

      def as_basic = generated("ProviderState", "type", @value, expression: @expression)
    end

    class MockServerURLGenerator
      include Base

      def initialize(regex:, example:)
        @regex = regex
        @example = example
      end

      def as_basic = generated("MockServerURL", "regex", @example, regex: @regex, example: @example)
    end
  end
end
