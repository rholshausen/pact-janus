# frozen_string_literal: true

module PactJanus
  # An argument the caller left out, where +nil+ would be JSON's null, a value like any other.
  ABSENT = Object.new.freeze
  private_constant :ABSENT

  # A shape helper's result: a class of its own, so that it is never mistaken for a plain Hash that
  # happens to have a +shape+ member (behavioural spec 'literal').
  class Shape
    # The shape document (shape spec §3).
    attr_reader :to_h

    # @api private Shapes come from {Shapes}.
    def initialize(node)
      @to_h = node.freeze
    end

    def ==(other) = other.is_a?(Shape) && other.to_h == to_h
    alias eql? ==

    def hash = to_h.hash
  end

  # A body of a named media type, from {Shapes#content}: it names a whole slot, so only a body takes one.
  Content = Data.define(:media_type, :document)

  # A header's list, from {Shapes#header_list}: a fact about field lines, so only a header takes one.
  HeaderList = Data.define(:elements)

  # What a plain value means (behavioural spec 'literal'), and which values JSON has.
  # @api private
  module Literal
    module_function

    # +template+ as a shape: a helper's result as authored, a Hash as +object+, an Array as +array+, and
    # anything else as +equality+.
    def compile(template)
      case template
      when Shape then template.to_h
      when Content
        raise TypeError, "content declares a whole slot's media type, so it belongs directly in a body: " \
                         "a member of a document has no content type of its own"
      when HeaderList
        raise TypeError, "header_list describes an HTTP header's field lines, so it belongs directly as a " \
                         "request or response header's value: nothing else has field lines"
      when Hash then { "shape" => "object", "members" => members(template) { |value| compile(value) } }
      when Array then { "shape" => "array", "entries" => template.map { |entry| compile(entry) } }
      else { "shape" => "equality", "example" => scalar(template) }
      end
    end

    # +hash+ with its keys as Strings and each value as the block answers it, in the order written.
    def members(hash)
      hash.each_with_object({}) do |(key, value), members|
        name = key.to_s
        raise ArgumentError, "'#{name}' is given twice, as a Symbol and as a String" if members.key?(name)

        members[name] = yield(value, name)
      end
    end

    # +value+ as data, refusing at the call what JSON has no value for.
    def data(value)
      case value
      when Hash then members(value) { |each| data(each) }
      when Array then value.map { |each| data(each) }
      else scalar(value)
      end
    end

    def scalar(value)
      case value
      when nil, true, false, String, Integer then return value
      when Float then return value if value.finite?
      end
      raise TypeError, "#{value.inspect} is a #{value.class}, which is not a JSON value: write the String, " \
                       "number, true, false or nil you mean"
    end
  end
  private_constant :Literal

  # The shape helpers (behavioural spec, category 'shape'), each one operator of the shape language and no
  # more: what a value admits, and which variants it has, are the engine's to say. Call them on the module,
  # or +include PactJanus::Shapes+ in a test. Where a shape is expected, a plain value means itself: a Hash
  # is an object with these members, an Array these elements in order, and a scalar exactly that value.
  module Shapes
    # The operators a node for one value has: what {#generated} may name a generator on.
    ONE_VALUE = %w[equality integer number decimal string boolean datetime date time regex].freeze
    private_constant :ONE_VALUE

    # What a Regexp carries outside its source.
    REGEXP_FLAGS = { Regexp::IGNORECASE => "i", Regexp::MULTILINE => "m", Regexp::EXTENDED => "x",
                     Regexp::NOENCODING => "n" }.freeze
    private_constant :REGEXP_FLAGS

    module_function

    # A JSON body. It adds nothing to its document, which is JSON without it.
    def json(document) = Shape.new(Literal.compile(document))

    # A body of +media_type+, written as given. +document+ is what the type's component decodes it to.
    def content(media_type, document) = Content.new(media_type:, document:)

    # A header whose value is a list: these elements, in order, however its field lines frame them.
    def header_list(*elements) = HeaderList.new(elements:)

    # A path matching +template+, each <tt>{name}</tt> in it one or more characters that are not +/+. A
    # consumer's request needs an +example+, which a verifier sends.
    def path_template(template, example: template)
      Shape.new({ "shape" => "http:path", "template" => template, "example" => example })
    end

    def integer(example) = Shapes.one("integer", example)
    def number(example) = Shapes.one("number", example)
    def decimal(example) = Shapes.one("decimal", example)
    def string(example) = Shapes.one("string", example)
    def boolean(example) = Shapes.one("boolean", example)

    # ISO-8601 unless a +format+ is given.
    def datetime(example, format: nil) = Shapes.one("datetime", example, "format" => format)
    def date(example, format: nil) = Shapes.one("date", example, "format" => format)
    def time(example, format: nil) = Shapes.one("time", example, "format" => format)

    # A String matching +pattern+, a String or a Regexp, anywhere in it. The engine's patterns are RE2's, in
    # which +^+ and +$+ are the ends of the whole value and not of a line. A Regexp with flags is refused.
    def regex(pattern, example)
      return Shapes.one("regex", example, "pattern" => pattern) unless pattern.is_a?(Regexp)

      flags = REGEXP_FLAGS.filter_map { |flag, letter| letter if pattern.options.anybits?(flag) }.join
      return Shapes.one("regex", example, "pattern" => pattern.source) if flags.empty?

      raise ArgumentError, "regex(#{pattern.inspect}): its flags (#{flags}) are not in a shape's pattern; " \
                           "write them in it, as '(?i)', or leave them out"
    end

    # One of these values. The first is the example.
    def any_of(*options)
      raise ArgumentError, "any_of needs at least one value" if options.empty?

      options = options.map { |option| Literal.scalar(option) }
      Shape.new({ "shape" => "any-of", "options" => options, "example" => options.first })
    end

    # A discriminated union: each of +alternatives+, by name, binds +discriminator+ to its own literal.
    def one_of(discriminator, alternatives)
      compiled = Literal.members(alternatives) { |alternative| Literal.compile(alternative) }
      Shape.new({ "shape" => "one-of", "discriminator" => discriminator.to_s, "alternatives" => compiled })
    end

    # A value that may be absent.
    def optional(of) = Shape.new({ "shape" => "optional", "of" => Literal.compile(of) })

    # A value that may be null.
    def nullable(of) = Shape.new({ "shape" => "nullable", "of" => Literal.compile(of) })

    # A member that must be absent.
    def forbidden = Shape.new({ "shape" => "forbidden" })

    # An array of elements like +items+: at least one, and no most, unless +min+ or +max+ says otherwise.
    def each_like(items, min: nil, max: nil)
      items = Literal.compile(items)
      Shape.new({ "shape" => "each-like", "items" => items, "min" => min, "max" => max }.compact)
    end

    # A value the engine makes fresh wherever it produces one, from the generator +generator+ names, while
    # the contract records the example of +of+ (ADR 0085): a plain scalar, or a helper's for one value.
    def generated(of, generator, config = nil)
      node = Literal.compile(of)
      if node.key?("generator")
        raise ArgumentError, "generated(..., '#{generator}'): the value is already generated by " \
                             "'#{node["generator"]["name"]}', and a value has one generator"
      end
      unless ONE_VALUE.include?(node["shape"])
        inside = "; write #{node["shape"]}(generated(...))" if %w[optional nullable].include?(node["shape"])
        raise ArgumentError, "generated(..., '#{generator}'): a generator makes one value, so it is named " \
                             "on a plain value or a helper's for one, not on '#{node["shape"]}'#{inside}"
      end
      named = { "name" => generator, "config" => config && Literal.data(config) }.compact
      Shape.new(node.merge("generator" => named))
    end

    # @api private A node for one value: its operator, its facets that were given, and its example.
    def self.one(operator, example, facets = {})
      Shape.new({ "shape" => operator, **facets.compact, "example" => Literal.scalar(example) })
    end

    public

    # Two names a test framework has too: Minitest's runner asks each test for its +time+, and rspec-mocks'
    # +boolean+ matches an argument. Neither takes one, and every shape does, so without one it is theirs.
    %i[time boolean].each do |name|
      shape = method(name)
      remove_method name
      define_method(name) do |*example, **options|
        example.empty? && defined?(super) ? super() : shape.call(*example, **options)
      end
    end
  end
end
