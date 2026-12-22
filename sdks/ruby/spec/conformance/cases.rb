# frozen_string_literal: true

require "json"
require_relative "../support/spec_documents"

module Conformance
  SUITE = SpecDocuments::ROOT.join("conformance")
  LANGUAGE = "ruby"

  # The corpus, as this SDK reads it.
  module Cases
    module_function

    # Every case that is Ruby's to run, by id: not a facade's or a framework's, of which it has none yet.
    def to_run
      SUITE.glob("cases/*/*.json").map { |path| JSON.parse(path.read(encoding: "UTF-8")) }
           .reject { |test_case| %w[facade framework].include?(test_case["category"]) }
           .sort_by { |test_case| test_case["id"] }
    end

    # The file that is a case's test in Ruby.
    def subject(test_case)
      file = test_case["subjects"].fetch(LANGUAGE)
      SUITE.join("cases", test_case["category"], file)
    end
  end
end
