# frozen_string_literal: true

require "json"
require_relative "../support/spec_documents"

module Conformance
  SUITE = SpecDocuments::ROOT.join("conformance")
  LANGUAGE = "ruby"

  # The corpus, as this SDK reads it.
  module Cases
    module_function

    # Every case that is Ruby's to run, by id: a facade's when Ruby ships the facade, and a framework's when
    # it has a subject for a Ruby one.
    def to_run
      SUITE.glob("cases/*/*.json").map { |path| JSON.parse(path.read(encoding: "UTF-8")) }
           .select { |test_case| ours?(test_case) }
           .sort_by { |test_case| test_case["id"] }
    end

    def ours?(test_case)
      case test_case["category"]
      when "framework" then framework_subjects(test_case).any?
      when "facade" then listed("facades").fetch(test_case["facade"])["language"] == LANGUAGE
      else true
      end
    end

    # A framework case's subjects for Ruby's frameworks, by framework.
    def framework_subjects(test_case)
      test_case["subjects"].select do |framework, _|
        listed("frameworks").fetch(framework)["language"] == LANGUAGE
      end
    end

    # What +facades.json+ or +frameworks.json+ says of each one it lists.
    def listed(kind)
      (@listed ||= {})[kind] ||= JSON.parse(SUITE.join("#{kind}.json").read(encoding: "UTF-8")).fetch(kind)
    end

    # The file that is a case's test in Ruby.
    def subject(test_case)
      file = test_case["subjects"].fetch(LANGUAGE)
      SUITE.join("cases", test_case["category"], file)
    end
  end
end
