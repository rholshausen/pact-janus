# frozen_string_literal: true

require "fileutils"
require "json"
require_relative "cases"

module Conformance
  # What one case came to: why it failed, when it did, and the digest of the contract a live one wrote, which
  # the checker compares across the SDKs (ADR 0063).
  Result = Data.define(:test_case, :failures, :digest)

  # The report the suite's checker reads (conformance/README.md §5).
  module Report
    module_function

    def write(results)
      file = ENV["JANUS_CONFORMANCE_REPORT"] || File.expand_path("../../../../target/conformance/ruby.json",
                                                                 __dir__)
      sdk = { name: "pact-janus-ruby", version: PactJanus::VERSION, language: LANGUAGE, "not-implemented": NOT_IMPLEMENTED }
      cases = results.map { |result| entry(result) }.sort_by { |entry| entry["id"] }
      FileUtils.mkdir_p(File.dirname(file))
      File.write(file, "#{JSON.pretty_generate("$format": "janus-conformance-report/1", sdk:, cases:)}\n")
    end

    def entry(result)
      failed = result.failures.any?
      { "id" => result.test_case["id"], "covers" => result.test_case["covers"],
        "status" => failed ? "failed" : "passed",
        "detail" => (result.failures.join("\n") if failed), "contract-sha256" => result.digest }.compact
    end
  end
end
