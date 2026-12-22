# frozen_string_literal: true

module Conformance
  # A case's DSL usage, replayed through this SDK's own surface. It knows how each primitive is spelled in
  # Ruby, and nothing of what one means.
  class Dsl
    include PactJanus::Shapes

    # Primitives spelled by their own name, with their arguments as the case has them.
    VALUES = %w[integer number decimal string boolean regex any-of].freeze
    # Primitives around one template.
    WRAPPERS = %w[literal json optional nullable].freeze

    def initialize(janus)
      @janus = janus
    end

    # The chain a case scripts, one call per member.
    def build(script)
      message = script.key?("message") || script.key?("message-request")
      chain = message ? @janus.message(script["description"]) : @janus.interaction(script["description"])
      (script["given"] || []).each do |state|
        chain.given(state["name"], *([params(state["params"])] if state.key?("params")))
      end
      (script["exclude"] || []).each { |each| chain.exclude(each["when"], each["reason"]) }
      chain.request(**parts(script["message-request"])) if script.key?("message-request")
      chain.contents(**parts(script["message"])) if script.key?("message")
      chain.request(**parts(script["request"])) if script.key?("request")
      chain.response(**parts(script["response"])) if script.key?("response")
      chain
    end

    # Plain JSON as written, and an object carrying +$+ as the helper call it names.
    def template(value)
      return call(value) if call?(value)

      case value
      when Array then value.map { |each| template(each) }
      when Hash then value.transform_values { |each| template(each) }
      else value
      end
    end

    private

    def parts(slots)
      slots.to_h do |name, value|
        fields = %w[query headers].include?(name)
        [name.to_sym, fields ? value.transform_values { |each| field(each) } : template(value)]
      end
    end

    # A header or query value: a helper call resolved, and anything else, one the rule refuses included,
    # handed over as the case wrote it.
    def field(value) = call?(value) ? call(value) : value

    # A state's parameters, with every binding resolved however deep it is: refusing one that is nested is
    # the SDK's to do.
    def params(value)
      return binding_call(value) if call?(value)

      value.is_a?(Hash) ? value.transform_values { |each| params(each) } : value
    end

    def binding_call(call)
      dimension, second, *default = call["args"]
      return PactJanus.when_variant(dimension, second) if call["$"] == "when-variant"

      PactJanus.variant_cases(dimension, second, **(default.empty? ? {} : { default: default.first }))
    end

    def call(call)
      name = call["$"]
      args = call["args"] || []
      return public_send_shape(name, args) if VALUES.include?(name)
      return template(args.first) if name == "literal"
      return public_send_shape(name, [template(args.first)]) if WRAPPERS.include?(name)

      structural(name, args, call["options"])
    end

    def structural(name, args, options)
      case name
      when "content" then content(args[0], template(args[1]))
      when "datetime", "date", "time" then public_send_shape(name, args.first(1), format: args[1])
      when "one-of" then one_of(args[0], args[1].transform_values do |each|
        each.transform_values do |one|
          template(one)
        end
      end)
      when "forbidden" then forbidden
      when "each-like" then each_like(template(args[0]), **(options || {}).transform_keys(&:to_sym))
      when "generated" then generated(template(args[0]), args[1], *([options] if options))
      when "header-list" then header_list(*args)
      when "path-template" then path_template(args[0], **{ example: args[1] }.compact)
      else raise "the case names a shape primitive this SDK does not implement: '#{name}'"
      end
    end

    def public_send_shape(name, args, **) = PactJanus::Shapes.public_send(name.tr("-", "_"), *args, **)

    def call?(value) = value.is_a?(Hash) && value["$"].is_a?(String)
  end
end
