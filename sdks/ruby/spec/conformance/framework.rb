# frozen_string_literal: true

require "digest"
require "fileutils"
require "json"
require "open3"
require "rbconfig"
require "tmpdir"
require_relative "cases"
require_relative "checks"

module Conformance
  # A framework case (conformance/README.md §3.2, ADR 0078): each of its subjects for a Ruby framework is a
  # test file, run as a user runs one, by the framework's own command in a project and a process of its own.
  # What the framework prints is the framework's; this reads it, and decides nothing the case means.
  class Framework
    include Checks

    # What one run of a subject did: each test's name and its failure or +nil+, the suite's own failure
    # beyond its tests or +nil+, what it printed, and whether it passed as a whole.
    Run = Data.define(:tests, :suite, :stdout, :passed)

    LIBRARY = File.expand_path("../../lib", __dir__)

    def initialize(test_case, failures)
      @case = test_case
      @expected = test_case["expect"]
      @all = failures
    end

    # Runs every subject, and answers the digest of the one contract they wrote.
    def run
      digests = {}
      Cases.framework_subjects(@case).each do |framework, file|
        @failures = []
        Dir.mktmpdir("janus-framework-") { |dir| digests[framework] = subject(framework, file, dir) }
        @all.concat(@failures.map { |failure| "[#{framework}] #{failure}" })
      end
      written = digests.values.flatten.uniq
      @all << "the frameworks wrote different contracts: #{digests}" if written.size > 1
      written.first
    end

    private

    def subject(framework, file, dir)
      FileUtils.cp(File.join(SUITE, "cases", @case["category"], file), dir)
      @case.fetch("project", {}).each do |path, content|
        at = File.join(dir, path)
        FileUtils.mkdir_p(File.dirname(at))
        File.write(at, content.is_a?(String) ? content : "#{JSON.pretty_generate(content)}\n")
      end
      ran = framework == "rspec" ? rspec(file, dir) : minitest(file, dir)
      check(ran)
      contracts(File.join(dir, "contracts"))
    end

    def command(dir, *)
      # A user's test asks for no log.
      environment = { "RUST_LOG" => nil, "LOG_LEVEL" => nil }
      out, err, status = Open3.capture3(environment, RbConfig.ruby, "-I", LIBRARY, *, chdir: dir)
      [out.force_encoding(Encoding::UTF_8), err.force_encoding(Encoding::UTF_8), status.success?]
    end

    def rspec(file, dir)
      out, err, passed = command(dir, "-S", "rspec", "--format", "progress", "--format", "json", "--out",
                                 "rspec.json", file)
      raise "RSpec wrote no report:\n#{out}#{err}" unless File.exist?(File.join(dir, "rspec.json"))

      report = JSON.parse(File.read(File.join(dir, "rspec.json"), encoding: "UTF-8"))
      tests = report["examples"].to_h do |each|
        [plain(each["description"]), each.dig("exception", "message")]
      end
      outside = report.dig("summary", "errors_outside_of_examples_count").positive?
      Run.new(tests:, suite: (report["messages"].join("\n") if outside), stdout: out, passed:)
    end

    # Minitest names a test as it starts, a failed one again in a numbered section, and prints what fails a
    # run beyond its tests on standard error.
    def minitest(file, dir)
      out, err, passed = command(dir, file, "--verbose")
      sections = out.split(/^ +\d+\) (?:Failure|Error):\n/).drop(1)
      failed = sections.to_h { |section| [section[/#(.+?)(?: \[\S+:\d+\])?:$/, 1], section] }
      tests = out.scan(/^\w+#(test_.+?) = /).flatten.to_h do |name|
        [plain(name.sub(/\Atest_(?:\d{4}_)?/, "")), failed[name]]
      end
      raise "Minitest ran no test:\n#{out}#{err}" if tests.empty?

      Run.new(tests:, suite: (err unless err.empty?), stdout: out, passed:)
    end

    # A test's name as a method's is written, which is how the two frameworks' names are alike.
    def plain(name) = name.downcase.gsub(/[^a-z0-9]/, "_")

    def check(ran)
      expected = @expected["tests"].to_h { |test| [plain(test["test"]), test["fails"]] }
      same("the tests that ran differ", expected.keys.sort, ran.tests.keys.sort)
      expected.each { |name, fails| said("the test '#{name}'", fails, ran.tests[name]) }
      said("the suite", @expected.dig("suite", "fails"), ran.suite)
      failing = expected.values.any? || @expected.key?("suite")
      same("whether the run passed as a whole", !failing, ran.passed)
      (@expected.dig("output", "stdout") || []).each do |text|
        @failures << "standard output does not say '#{text}':\n#{ran.stdout}" unless ran.stdout.include?(text)
      end
    end

    # Holds a failure to what the case expects it to say, or to there being none.
    def said(what, expected, actual)
      return (@failures << "#{what} failed: #{actual}" if actual) unless expected
      return @failures << "#{what} did not fail, and the case expects it to" unless actual

      missing = expected.reject { |text| actual.include?(text) }
      @failures << "#{what} failed without saying #{missing}: #{actual}" if missing.any?
    end

    # Checks each contract the case names, and answers the digests of those the run wrote.
    def contracts(dir)
      (@expected["contracts"] || {}).each do |name, wanted|
        file = File.join(dir, name)
        same("whether #{name} was written", wanted.fetch("written", true), File.exist?(file))
        if wanted["content"] && File.exist?(file)
          content(name, wanted["content"],
                  JSON.parse(File.read(file)))
        end
      end
      Dir.glob("*.json", base: dir).map { |name| Digest::SHA256.file(File.join(dir, name)).hexdigest }
    end
  end
end
