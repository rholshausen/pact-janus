# frozen_string_literal: true

# The builders: what a chain describes, and nothing it sends.
module PactJanus
  # A provider-state parameter bound to the running variant, from {PactJanus.when_variant} or
  # {PactJanus.variant_cases}: written as a parameter's own value in +given+, which names it.
  # @api private
  VariantBinding = Data.define(:dimension, :cases, :default) do
    # The binding document for the parameter +name+ (variant semantics spec §6.2).
    def written_as(name)
      binding = { "name" => name, "dimension" => dimension, "cases" => cases }
      default.equal?(ABSENT) ? binding : binding.merge("default" => default)
    end
  end

  # A state parameter that is true exactly when the running variant is at +point+ of +dimension+.
  def self.when_variant(dimension, point)
    VariantBinding.new(dimension: dimension.to_s, cases: [{ "point" => point.to_s, "value" => true }],
                       default: false)
  end

  # A state parameter whose value the running variant's point of +dimension+ chooses from +cases+, a Hash of
  # points to values. At a point it does not name, the value is +default+, and without one there is none.
  def self.variant_cases(dimension, cases, default: ABSENT)
    raise ArgumentError, "variant_cases('#{dimension}'): give at least one case" if cases.empty?

    cases = Literal.data(cases).map { |point, value| { "point" => point, "value" => value } }
    default = Literal.data(default) unless default.equal?(ABSENT)
    VariantBinding.new(dimension: dimension.to_s, cases:, default:)
  end

  # What an interaction's chain and a message's share. Each call answers the chain itself, and building one
  # sends the engine nothing: {Janus#execute} does.
  # @api private
  module Chain
    attr_reader :description

    def initialize(description)
      @description = description
      @states = []
      @exclusions = []
      @parts = {}
      @content_types = {}
    end

    # Requires a provider state, with its parameters: <tt>given("an order exists", id: 42)</tt>. A parameter
    # written with {PactJanus.when_variant} or {PactJanus.variant_cases} follows the running variant.
    def given(name, params = {})
      literal = {}
      bindings = []
      Literal.members(params) do |value, key|
        next bindings << value.written_as(key) if value.is_a?(VariantBinding)

        literal[key] = Literal.data(value)
      end
      state = { "name" => name, "params" => literal, "variant-params" => bindings }
      @states << state.reject { |_, value| value.empty? }
      self
    end

    # Leaves out a combination the provider cannot produce, saying why:
    # <tt>exclude({ status: "SHIPPED", shippedAt: "absent" }, "a shipped order is dated")</tt>. +points+ is a
    # Hash of dimensions to points, or an Array of pairs.
    def exclude(points, reason)
      points = points.map { |dimension, point| { "dimension" => dimension.to_s, "point" => point.to_s } }
      @exclusions << { "when" => points, "reason" => reason }
      self
    end

    # The interaction-spec document this chain describes.
    def to_h
      {
        "description" => description,
        "transport" => transport,
        "states" => (@states.dup unless @states.empty?),
        "parts" => @parts.dup,
        "content-types" => (@content_types.dup unless @content_types.empty?),
        "policy" => ({ "exclude" => @exclusions.dup } unless @exclusions.empty?)
      }.compact
    end

    private

    # Declares a part from its slots, and its body's media type when it has one to declare.
    def declare(part, slots, media_type = nil)
      @parts[part] = slots
      @content_types.delete(part)
      @content_types[part] = { "body" => media_type } if media_type
      self
    end

    # A body's shape, and the media type +content+ named.
    def body_slot(body)
      return [Literal.compile(body), nil] unless body.is_a?(Content)

      [Literal.compile(body.document), body.media_type]
    end
  end
  private_constant :Chain

  # An HTTP interaction, from {Janus#interaction}: what the consumer sends, and what it needs of the answer.
  class Interaction
    include Chain

    # Declares the request. A part not given is not declared. +query+ and +headers+ are Hashes of a name to a
    # value, an Array of values, or a shape its one value matches; a header may be a +header_list+.
    def request(method: ABSENT, path: ABSENT, query: ABSENT, headers: ABSENT, body: ABSENT)
      http_part("request", { "method" => method, "path" => path }, query:, headers:, body:)
    end

    # Declares the response, as {#request} does a request.
    def response(status: ABSENT, headers: ABSENT, body: ABSENT)
      http_part("response", { "status" => status }, headers:, body:)
    end

    private

    def transport = { "kind" => "http", "mode" => "passive" }

    def http_part(part, templates, headers:, body:, query: ABSENT)
      slots = templates.reject { |_, template| template.equal?(ABSENT) }
                       .transform_values { |template| Literal.compile(template) }
      slots["query"] = Fields.compile("query", query) unless query.equal?(ABSENT)
      slots["headers"] = Fields.compile("headers", headers) unless headers.equal?(ABSENT)
      slots["body"], media_type = body_slot(body) unless body.equal?(ABSENT)
      declare(part, slots, media_type)
    end
  end

  # Headers and query parameters: names to lists of values (behavioural spec 'request', shape spec §3.6).
  # @api private
  module Fields
    # The largest whole number every language reads exactly, 2^53 - 1.
    LARGEST = (2**53) - 1

    module_function

    # A name is written as given in a query, and lower-cased in headers, where two that become one are
    # refused rather than one of them dropped.
    def compile(slot, fields)
      members = fields.each_with_object({}) do |(key, value), compiled|
        name = slot == "headers" ? key.to_s.downcase : key.to_s
        if compiled.key?(name)
          raise ArgumentError, "#{slot}: '#{key}' is already declared as '#{name}'; give one name an Array " \
                               "of values instead of declaring it twice"
        end
        compiled[name] = field(slot, value, "#{slot}.#{name}")
      end
      { "shape" => "object", "members" => members }
    end

    def field(slot, value, where)
      case value
      when Shape then listed(value.to_h)
      when HeaderList
        return list(value, where) if slot == "headers"

        raise TypeError,
              "#{where}: header_list describes a header's field lines, and a query parameter has none"
      when Content
        raise TypeError, "#{where}: content declares a body's media type, and this is not a body"
      when Array then { "shape" => "equality", "example" => value.map { |one| text(one, where) } }
      else { "shape" => "equality", "example" => [text(value, where)] }
      end
    end

    # The one value a shape describes, in the list a field is. Absence is the field's and not the value's,
    # so the list goes inside +optional+, and +forbidden+ has none.
    def listed(node)
      case node["shape"]
      when "forbidden" then node
      when "optional" then node.merge("of" => listed(node["of"]))
      else { "shape" => "each-like", "items" => node, "min" => 1, "max" => 1 }
      end
    end

    # A +header_list+ (ADR 0082). Its example is the one field line a mock serves.
    def list(list, where)
      elements = list.elements.map { |element| text(element, where) }
      { "shape" => "http:list", "elements" => elements, "example" => [elements.join(", ")] }
    end

    # The one String that spells a value, where every language spells it alike (ADR 0019).
    def text(value, where)
      case value
      when String then value
      when true, false then value.to_s
      else
        whole = value.is_a?(Integer) || (value.is_a?(Float) && value.finite? && value == value.floor)
        return value.to_i.to_s if whole && value.abs <= LARGEST

        raise TypeError, "#{where}: #{value.inspect} has no spelling every Janus SDK agrees on; give a " \
                         "String, a whole number up to 2^53 - 1, true or false, an Array of those, or a shape"
      end
    end
  end
  private_constant :Fields
end
