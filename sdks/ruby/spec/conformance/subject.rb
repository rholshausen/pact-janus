# frozen_string_literal: true

require "json"
require "open3"
require "rbconfig"
require "tmpdir"
require_relative "cases"

module Conformance
  # A case whose test is Ruby's own (conformance/README.md §3.1): an RSpec file, run by RSpec's command line
  # in a process and a directory of its own, as its users run one.
  class Subject
    def initialize(test_case, failures)
      @case = test_case
      @failures = failures
    end

    def run
      Dir.mktmpdir("janus-subject-") do |dir|
        report = File.join(dir, "rspec.json")
        lib = File.expand_path("../../lib", __dir__)
        # A user's test asks for no log; and rspec finds no options file here to load.
        environment = { "RUST_LOG" => nil, "LOG_LEVEL" => nil }
        command = [RbConfig.ruby, "-I", lib, "-S", "rspec", "--format", "json", "--out", report,
                   Cases.subject(@case).to_s]
        output, = Open3.capture2e(environment, *command, chdir: dir)
        raise "RSpec wrote no report:\n#{output}" unless File.exist?(report)

        check(JSON.parse(File.read(report, encoding: "UTF-8")), output.force_encoding(Encoding::UTF_8))
      end
    end

    private

    def check(report, output)
      outside = report.dig("summary", "errors_outside_of_examples_count")
      @failures << "the subject failed outside its tests:\n#{output}" unless outside.zero?
      ran = report["examples"].to_h { |example| [example["description"], example] }
      expected = @case.dig("expect", "tests").to_h { |test| [in_words(test["test"]), test["fails"]] }
      (ran.keys - expected.keys).each do |name|
        @failures << "the subject has a test the case does not name: '#{name}'"
      end
      expected.each { |name, fails| test(name, fails, ran[name]) }
      (@case.dig("expect", "engine-log") || []).each do |said|
        @failures << "the log does not say '#{said}':\n#{output}" unless output.include?(said)
      end
    end

    def test(name, fails, example)
      return @failures << "the subject has no test '#{name}'" unless example

      said = example.dig("exception", "message")
      return (@failures << "'#{name}' failed: #{said}" if said) unless fails
      return @failures << "'#{name}' passed, and the case expects it to fail" unless said

      missing = fails.reject { |text| said.include?(text) }
      @failures << "'#{name}' failed without saying #{missing}: #{said}" if missing.any?
    end

    # The case's name for a test as an example is described: +patternWithFlags+ is +pattern with flags+.
    def in_words(name) = name.gsub(/([A-Z])/) { " #{::Regexp.last_match(1).downcase}" }
  end
end
