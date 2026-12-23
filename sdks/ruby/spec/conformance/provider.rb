# frozen_string_literal: true

require "net/http"
require "pathname"
require "stringio"
require "tmpdir"
require_relative "checks"
require_relative "live_provider"
require_relative "scripted_engine"

module Conformance
  # A message a case scripts, as this SDK's: its body bytes, a String, or a JSON value.
  def self.message(script)
    body = script["bytes"]&.unpack1("m") || script["text"] || script["json"]
    PactJanus::ProducedMessage.new(body:, content_type: script["content-type"],
                                   metadata: script.fetch("metadata", {}))
  end

  # Runs a provider case (conformance/README.md §3): a verifier built from the case's data, its handlers
  # recording each call, run against the case's scripted engine or, for a live case, the real one and a
  # provider served here. It knows how Ruby spells each primitive; what one must do is the case's.
  class Provider
    include Checks

    def initialize(test_case, failures)
      @case = test_case
      @script = test_case.fetch("verifier", {})
      @expected = test_case.fetch("expect", {})
      @failures = failures
      @calls = []
    end

    LOOPBACK = %r{\Ahttp://127\.0\.0\.1:\d+}
    private_constant :LOOPBACK

    def run
      @engine = ScriptedEngine.new(@case.fetch("engine", {})) unless @case["category"] == "live"
      served = LiveProvider.new(@case["provider"]) if @case["provider"] && !@engine
      Dir.mktmpdir("janus-provider-") do |dir|
        @dir = File.realpath(dir)
        verifier = PactJanus::Verifier.new(provider_url: @script["provider-url"] || served&.url.to_s,
                                           **options)
        handlers(verifier)
        verify(verifier) unless @case["verify"] == false
        check_engine
        check_hooks
        check_config
        check_calls
      end
    ensure
      served&.stop
    end

    private

    def options
      { pacts: @script["pacts"]&.each_with_index&.map { |document, index| pact(document, index + 1) },
        broker: @script["broker"], urls: @script["urls"], options: @script["options"],
        transport: @script["transport"], components: @script["components"],
        plugin_bridge: @script["plugin-bridge"], config: config,
        engine: (-> { @engine } if @engine) }.compact
    end

    # A String is the file's exact text (ADR 0063), and a document is written compactly.
    def pact(document, number)
      write("pact-#{number}.json", document.is_a?(String) ? document : JSON.generate(document))
    end

    # Relative to the working directory, as a test would write it.
    def config
      return unless @script["config"]

      Pathname(write("verifier.janus.yaml", @script["config"])).relative_path_from(Dir.pwd).to_s
    end

    def write(name, text) = File.join(@dir, name).tap { |path| File.binwrite(path, text) }

    def handlers(verifier)
      @script.fetch("state-handlers", []).each.with_index(1) do |script, number|
        state(verifier, script, "state-#{number}")
      end
      @script.fetch("request-filters", []).each.with_index(1) do |script, number|
        verifier.request_filter(**{ changes: script["changes"] }.compact) do |request|
          called("handler" => "request-filter-#{number}", "request" => request.dup)
          act(script) { request.merge(script.fetch("set", {})) }
        end
      end
      @script.fetch("message-producers", []).each.with_index(1) do |script, number|
        verifier.message(script["description"]) do |request|
          called("handler" => "message-#{number}", "request" => request)
          act(script) { Conformance.message(script["returns"]) }
        end
      end
    end

    def state(verifier, script, handler)
      behave = lambda do |action, params|
        called("handler" => handler, "action" => action, "params" => params)
        act(script[action]) { script[action]["returns"] }
      end
      teardown = ->(params) { behave.call("teardown", params) } if script["teardown"]
      verifier.state(script["state"], teardown:) { |params| behave.call("setup", params) }
    end

    def called(call) = @calls << call

    def act(script)
      raise script["throws"] if script.key?("throws")
      raise PactJanus::StateUnsupportedError, script["unsupported"] if script["unsupported"]

      yield
    end

    def verify(verifier)
      outcome = result = nil
      printed = printing { outcome, result = verified(verifier) }
      same("what verify printed differs", @expected["printed"], printed) if @expected.key?("printed")
      wanted = @expected.fetch("outcome", outcome)
      differ("the outcome differs", wanted, outcome) unless subset?(wanted, outcome)
      (@expected["result"] || {}).each do |member, value|
        same("the result's #{member} differs", value, result&.public_send(member))
      end
    end

    # What the block writes to standard output, line by line.
    def printing
      stdout = $stdout
      $stdout = StringIO.new
      yield
      $stdout.string.lines(chomp: true)
    ensure
      $stdout = stdout
    end

    # How +verify+ ended, as the cases' language-independent outcome (conformance/README.md §4), and its
    # result.
    def verified(verifier)
      ["ok", verifier.verify]
    rescue PactJanus::VerificationFailedError => e
      failed = e.failures.map { |each| each.slice("interaction", "variant") }
      says = Hash(@expected["outcome"]).fetch("says", []).select { |text| e.message.include?(text) }
      [{ "error" => "verification-failed", "failed" => failed, "says" => says }, e.result]
    rescue PactJanus::EngineError => e
      [{ "error" => "engine-error", "code" => e.code }, nil]
    rescue ArgumentError
      raise unless @engine&.ops&.empty?

      [{ "error" => "refused" }, nil]
    end

    def check_hooks
      return unless @engine

      hooks = @engine.body_of("verification/verify")&.dig("target", "hooks")
      same("target.hooks differs", @expected["hooks"], normalised(hooks)) if @expected.key?("hooks")
      if @expected.key?("invocations")
        same("the endpoint's answers differ", @expected["invocations"], @engine.invocations)
      end
      return unless @expected["endpoint-closed"]

      urls = hooks["hooks"].values.flatten.map { |entry| entry.dig("run", "url").to_s }
      url = urls.find { |each| LOOPBACK.match?(each) }
      @failures << "the endpoint at #{url} still answers after verify ended" if answers?(url)
    end

    # The hooks with each loopback url as <tt>loopback:<path></tt> and each run's token as <tt><token></tt>.
    def normalised(value)
      case value
      when Hash then value.transform_values { |each| normalised(each) }
      when Array then value.map { |each| normalised(each) }
      when String then value.sub(LOOPBACK, "loopback:").sub(/\ABearer \h{32,}\z/, "Bearer <token>")
      else value
      end
    end

    def answers?(url)
      Net::HTTP.post(URI(url), "{}")
      true
    rescue Errno::ECONNREFUSED
      false
    end

    def check_config
      return unless @expected["config-loaded"]

      same("config/load's path is not the file's from the root", File.join(@dir, "verifier.janus.yaml"),
           @engine.body_of("config/load")&.fetch("path"))
    end

    def check_calls
      return unless (wanted = @expected["handler-calls"])

      alike = wanted.size == @calls.size && wanted.zip(@calls).all? { |each, call| subset?(each, call) }
      differ("the handlers were called differently", wanted, @calls) unless alike
    end
  end
end
