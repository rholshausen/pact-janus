# frozen_string_literal: true

require "json"
require_relative "../support/spec_documents"

module Conformance
  SUITE = SpecDocuments::ROOT.join("conformance")
  LANGUAGE = "ruby"

  # The primitives this SDK does not implement yet, which its report names (ADR 0125): the provider side's
  # (staged plan S6.1b3).
  NOT_IMPLEMENTED = %w[verifier state-handler request-filter message-producer verify shape-recorder observe
                       observe-message finish-recording].freeze

  # The corpus, as this SDK reads it.
  module Cases
    module_function

    # Every case that is Ruby's to run, by id: not a facade's or a framework's, of which it has none yet, and
    # not one that covers a primitive it does not implement.
    def to_run
      left_out = not_implemented
      SUITE.glob("cases/*/*.json").map { |path| JSON.parse(path.read(encoding: "UTF-8")) }
           .reject { |test_case| %w[facade framework].include?(test_case["category"]) }
           .reject { |test_case| test_case["covers"].intersect?(left_out) }
           .sort_by { |test_case| test_case["id"] }
    end

    # The conformance ids of the primitives this SDK does not implement.
    def not_implemented
      path = SpecDocuments::ROOT.join("Documentation/specs/sdk-specification/behavioural-spec.json")
      primitives = JSON.parse(path.read(encoding: "UTF-8")).fetch("primitives")
      mine, = primitives.partition { |primitive| NOT_IMPLEMENTED.include?(primitive["id"]) }
      mine.flat_map { |primitive| primitive["conformance"] }
    end

    # The file that is a case's test in Ruby.
    def subject(test_case)
      file = test_case["subjects"].fetch(LANGUAGE)
      SUITE.join("cases", test_case["category"], file)
    end
  end
end
