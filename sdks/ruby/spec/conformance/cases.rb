# frozen_string_literal: true

require "json"
require_relative "../support/spec_documents"

module Conformance
  SUITE = SpecDocuments::ROOT.join("conformance")
  LANGUAGE = "ruby"

  # The corpus, as this SDK reads it.
  module Cases
    module_function

    # Every case that is Ruby's to run, by id: not a facade's, of which it has none yet, and a framework's
    # when it has a subject for a Ruby one.
    def to_run
      SUITE.glob("cases/*/*.json").map { |path| JSON.parse(path.read(encoding: "UTF-8")) }
           .select { |test_case| ours?(test_case) }
           .sort_by { |test_case| test_case["id"] }
    end

    def ours?(test_case)
      return framework_subjects(test_case).any? if test_case["category"] == "framework"

      test_case["category"] != "facade"
    end

    # A framework case's subjects for Ruby's frameworks, by framework.
    def framework_subjects(test_case)
      @frameworks ||= JSON.parse(SUITE.join("frameworks.json").read(encoding: "UTF-8")).fetch("frameworks")
      test_case["subjects"].select { |framework, _| @frameworks.fetch(framework)["language"] == LANGUAGE }
    end

    # The file that is a case's test in Ruby.
    def subject(test_case)
      file = test_case["subjects"].fetch(LANGUAGE)
      SUITE.join("cases", test_case["category"], file)
    end
  end
end
