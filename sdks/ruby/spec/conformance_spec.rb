# frozen_string_literal: true

require_relative "conformance/cases"
require_relative "conformance/report"
require_relative "conformance/runner"

# The SDK conformance suite (SDK spec §7, ADR 0017), run in Ruby: every case under conformance/cases that is
# Ruby's to run, an example each, and the report the suite's checker reads.
RSpec.describe "the SDK conformance suite", :engine do
  results = []
  after(:context) { Conformance::Report.write(results) }

  Conformance::Cases.to_run.each do |test_case|
    it "#{test_case["id"]}: #{test_case["title"]} #{test_case["covers"]}" do
      result = Conformance::Runner.new(test_case).run
      results << result
      expect(result.failures.join("\n")).to eq("")
    end
  end
end
