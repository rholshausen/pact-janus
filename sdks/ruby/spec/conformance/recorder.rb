# frozen_string_literal: true

require "tmpdir"
require_relative "checks"
require_relative "dsl"
require_relative "provider"
require_relative "scripted_engine"

module Conformance
  # Runs a recorder case (conformance/README.md §3): a shape recorder built from the case's data, each answer
  # observed in order and the recorder finished, against the case's scripted engine or the real one.
  class Recorder
    include Checks

    def initialize(test_case, failures)
      @case = test_case
      @script = test_case.fetch("recorder", {})
      @expected = test_case.fetch("expect", {})
      @failures = failures
      @dsl = Dsl.new(nil)
    end

    def run
      @engine = ScriptedEngine.new(@case.fetch("engine", {})) unless @case["category"] == "live"
      Dir.mktmpdir("janus-recorder-") do |dir|
        shapes = File.join(dir, "shapes")
        evidence = File.join(dir, "evidence")
        recorder = PactJanus::ShapeRecorder.new(
          provider: PROVIDER, shape_dir: shapes, evidence_dir: evidence, source: @script["source"],
          policy: @script["policy"], engine: (-> { @engine } if @engine)
        )
        observed = @script.fetch("observations", []).map { |each| ended { observe(recorder, each) } }
        written = recorder.finish unless @script["finish"] == false

        same("observe ended differently", @expected["observed"], observed) if @expected.key?("observed")
        check_engine
        check_written(written, File.join(shapes, "#{PROVIDER}.provider-shape.json"),
                      File.join(evidence, "#{PROVIDER}.json"))
      end
    end

    private

    def observe(recorder, script)
      options = script.slice("description", "states", "request").transform_keys(&:to_sym)
      operation = @dsl.template(script["operation"])
      if script["message"]
        options[:request] = Conformance.message(script["message-request"]) if script["message-request"]
        return recorder.observe_message(operation, Conformance.message(script["message"]), **options)
      end
      body = script.dig("response", "body")
      body &&= body["bytes"]&.unpack1("m") || body["text"]
      response = PactJanus::RecordedResponse.new(status: script["response"]["status"], body:,
                                                 headers: script["response"].fetch("headers", {}))
      recorder.observe(operation, response, **options)
    end

    # How +observe+ ended, as the cases' language-independent outcome.
    def ended
      sent = @engine&.ops&.size
      yield
      "ok"
    rescue PactJanus::EngineError => e
      { "error" => "engine-error", "code" => e.code }
    rescue ArgumentError, TypeError
      raise unless @engine && @engine.ops.size == sent

      { "error" => "refused" }
    end

    def check_written(written, shape, evidence)
      wanted = @expected["written"]
      same("what finish answered", wanted ? shape : nil, written) unless wanted.nil?
      @failures << "finish wrote no shape at #{shape}" if wanted && !File.exist?(shape)
      if wanted && @engine
        named = @engine.body_of("provider-shape-session/finalise").dig("write", "evidence")
        same("the evidence finalise named", evidence, named)
      end
      return unless @expected.key?("shape")

      same("the shape written", @expected["shape"], (JSON.parse(File.read(shape)) if File.exist?(shape)))
    end
  end
end
