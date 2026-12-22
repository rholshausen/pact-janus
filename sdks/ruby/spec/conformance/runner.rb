# frozen_string_literal: true

require "digest"
require "net/http"
require "tmpdir"
require_relative "dsl"
require_relative "report"
require_relative "scripted_engine"
require_relative "subject"

module Conformance
  # Runs one case against this SDK, and says how what it did differs from what the case expects.
  class Runner
    def initialize(test_case)
      @case = test_case
      @expected = test_case.fetch("expect", {})
      @failures = []
    end

    def run
      if @case.key?("subjects") then Subject.new(@case, @failures).run
      elsif @case["category"] == "translation" then translation
      else session
      end
      Result.new(test_case: @case, failures: @failures, digest: @digest)
    rescue StandardError => e
      @failures << "the case did not run: #{e.full_message(highlight: false)}"
      Result.new(test_case: @case, failures: @failures, digest: nil)
    end

    private

    def differ(what, expected, actual)
      @failures << "#{what}\n  expected: #{JSON.generate(expected)}\n  actual:   #{JSON.generate(actual)}"
    end

    def same(what, expected, actual) = expected == actual || differ(what, expected, actual)

    # What a chain builds, with no engine anywhere.
    def translation
      dsl = Dsl.new(PactJanus::Janus.new(consumer: CONSUMER, provider: PROVIDER))
      return refused(dsl) if @expected["refused"]

      built = dsl.build(@case["interaction"]).to_h
      same("the built interaction-spec document differs", @expected["spec"], built) if @expected.key?("spec")
      (@expected["at"] || {}).each { |path, value| same("at '#{path}'", value, pointer(built, path)) }
    end

    def refused(dsl)
      built = dsl.build(@case["interaction"]).to_h
      @failures << "the chain was accepted, and the case expects it refused: #{JSON.generate(built)}"
    rescue ArgumentError, TypeError
      nil
    end

    # The value at a JSON pointer, or +nil+ when the path is not there.
    def pointer(document, path)
      path.delete_prefix("/").split("/").reduce(document) do |here, token|
        token = token.gsub("~1", "/").gsub("~0", "~")
        here.is_a?(Array) ? here[Integer(token)] : here&.fetch(token, nil)
      end
    end

    # The SDK driving an engine: the case's scripted one, or for a live case the real one.
    def session
      Dir.mktmpdir("janus-conformance-") do |dir|
        @dir = dir
        @engine = ScriptedEngine.new(@case.fetch("engine", {})) unless @case["category"] == "live"
        @janus = PactJanus::Janus.new(consumer: CONSUMER, provider: PROVIDER, contract_dir: dir, **options)
        @dsl = Dsl.new(@janus)
        @dimensions = []
        @counts = []
        @case["steps"].each_with_index do |step, index|
          step(step, "step #{index + 1}", step.fetch("expect", {}))
        end
        check_engine if @engine
        check_variants
      ensure
        capture { @janus&.finalise }
      end
    end

    def options
      given = @case.fetch("janus", {})
      { components: given["components"], redaction: given["redaction"],
        overwrite_contract: given["overwrite-contract"], engine: (-> { @engine } if @engine) }.compact
    end

    def step(step, where, expected)
      if step.key?("build") then @dsl.build(step["build"])
      elsif step.key?("execute") then execute(step["execute"], where, expected)
      elsif step.key?("finalise") then finalise(where, expected)
      end
    end

    def execute(step, where, expected)
      closure = step.fetch("closure", {})
      calls = []
      handed = []
      interaction = @dsl.build(step["interaction"])
      outcome = capture do
        @janus.execute(interaction) do |subject, variant|
          calls << variant.id
          handed << subject
          @dimensions |= variant.assignment.map { |point| point["dimension"] }
          skipped = closure.fetch("skip-on", []).include?(variant.id)
          exchange(subject.url, closure["exchange"]) if closure["exchange"] && !skipped
          failing = closure.fetch("fail-on", []).intersect?([variant.id, "*"])
          raise "the consumer cannot handle variant '#{variant.id}'" if failing
        end
      end
      @counts << calls.size
      check_outcome(where, expected, outcome)
      ran = expected.fetch("closure-calls", calls)
      same("#{where}: the closure ran on different variants", ran, calls)
      received(where, expected["received"], handed) if expected.key?("received")
    end

    def finalise(where, expected)
      outcome = capture { @janus.finalise }
      file = File.join(@dir, "#{CONSUMER}-#{PROVIDER}.janus.json")
      text = File.binread(file).force_encoding(Encoding::UTF_8) if File.exist?(file)
      @digest = Digest::SHA256.hexdigest(text) if text && !@engine
      check_outcome(where, expected, outcome)
      return unless (contract = expected["contract"])

      same("#{where}: a contract was written", contract["written"], !text.nil?) if contract.key?("written")
      same("#{where}: the contract file's text", contract["text"], text) if contract.key?("text")
      content(where, contract["content"], text ? JSON.parse(text) : {}) if contract.key?("content")
    end

    # Interaction content and nothing else (ADR 0017): each interaction by its description, on the members
    # the case names.
    def content(where, expected, contract)
      recorded = contract.fetch("interactions", [])
      wanted = expected.fetch("interactions", [])
      same("#{where}: how many interactions the contract records", wanted.size, recorded.size)
      wanted.each do |interaction|
        about = "#{where}: '#{interaction["description"]}'"
        found = recorded.find { |each| each["description"] == interaction["description"] }
        next @failures << "#{about} is not in the contract" unless found

        interaction.each do |member, value|
          same("#{about} recorded a different '#{member}'", value, found[member])
        end
      end
    end

    def received(where, expected, handed)
      same("#{where}: how many messages the closure was handed", expected.size, handed.size)
      expected.zip(handed).each_with_index do |(wanted, message), index|
        message(wanted, message, "#{where}, call #{index + 1}")
      end
    end

    def message(wanted, message, where)
      return @failures << "#{where}: no message was handed" unless message

      read = { "json" => :json, "text" => :text, "content-type" => :content_type, "metadata" => :metadata }
      members = wanted.except("request")
      same("#{where}: the message handed differs", members, members.to_h do |name, _|
        [name, message.public_send(read.fetch(name))]
      end)
      message(wanted["request"], message.request, "#{where}'s request") if wanted.key?("request")
    end

    def check_outcome(where, expected, actual)
      wanted = expected["outcome"] or return
      actual = actual.slice(*wanted.keys) if wanted.is_a?(Hash) && actual.is_a?(Hash)
      same("#{where}: the outcome differs", wanted, actual)
    end

    def check_engine
      same("the operations sent differ", @expected["ops"], @engine.ops) if @expected.key?("ops")
      (@expected["frames"] || {}).each do |op, body|
        sent = @engine.body_of(op)
        differ("the '#{op}' frame's body does not have", body, sent) unless subset?(body, sent)
      end
      return unless @expected.key?("engine-closed")

      same("whether the engine was ended", @expected["engine-closed"],
           @engine.closed?)
    end

    def check_variants
      missing = @expected.fetch("dimensions", []) - @dimensions
      @failures << "the engine assigned no #{missing}; it assigned #{@dimensions.sort}" if missing.any?
      return unless (count = @expected["variant-count"])

      differ("how many variants the engine selected", count, @counts) unless @counts.include?(count)
    end

    def subset?(expected, actual)
      return expected == actual unless expected.is_a?(Hash) && actual.is_a?(Hash)

      expected.all? { |name, value| actual.key?(name) && subset?(value, actual[name]) }
    end

    # This SDK's failures, as the cases' language-independent outcomes (conformance/README.md §4).
    def capture
      yield
      "ok"
    rescue PactJanus::VariantsFailedError => e
      { "error" => "execute-failed", "variants" => e.failures.map { |failure| failure.variant.id } }
    rescue PactJanus::ContractWithheldError => e
      { "error" => "contract-withheld", "interactions" => e.interactions }
    rescue PactJanus::EngineError => e
      { "error" => "engine-error", "code" => e.code }
    end

    # A live case's consumer: the request it sends, and what it needs of the answer.
    def exchange(url, exchange)
      uri = URI(url)
      target = [exchange["path"], exchange["query"]].compact.join("?")
      headers = exchange.fetch("headers", {}).dup
      headers["Content-Type"] = "application/json" if exchange.key?("body")
      request = Net::HTTPGenericRequest.new(exchange["method"], exchange.key?("body"), true, target, headers)
      request.body = JSON.generate(exchange["body"]) if exchange.key?("body")
      response = Net::HTTP.start(uri.host, uri.port) { |http| http.request(request) }
      status = exchange["expect-status"]
      if status && response.code.to_i != status
        raise "the mock answered #{response.code}, not #{status}: #{response.body}"
      end
      return unless exchange.key?("expect-body") && JSON.parse(response.body) != exchange["expect-body"]

      raise "the mock served #{response.body}, not #{JSON.generate(exchange["expect-body"])}"
    end
  end
end
