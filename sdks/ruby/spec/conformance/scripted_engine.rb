# frozen_string_literal: true

require "fileutils"
require "json"

module Conformance
  CONSUMER = "web-app"
  PROVIDER = "orders-api"

  # The engine a case scripts (conformance/README.md §3): a frame pipe that records every operation the SDK
  # sends, and answers from the script.
  class ScriptedEngine
    # Every operation sent, in order.
    attr_reader :ops

    def initialize(script)
      @script = script
      @ops = []
      @bodies = []
      @handles = 0
      @closed = false
    end

    def closed? = @closed
    def close = @closed = true

    # The first body sent for +op+.
    def body_of(op) = (at = @ops.index(op)) && @bodies[at]

    # Every frame is through JSON and back, as a real pipe's is.
    def exchange(frame)
      frame = JSON.parse(JSON.generate(frame.to_h))
      op = frame["op"]
      @ops << op
      @bodies << frame["body"]
      PactJanus::Generated::Protocol::ResponseFrame.read({ "type" => "response", "id" => frame["id"],
                                                           **answer(op, frame["body"]) })
    end

    private

    def answer(op, body)
      scripted = @script.dig("errors", op)
      # +after+ answers that many calls the default way first: the engine that dies partway.
      return { "ok" => reply(op, body) } unless scripted && @ops.count(op) > scripted.fetch("after", 0)

      details = { **scripted.fetch("details", {}), **scripted.slice("problems") }
      { "error" => { "code" => scripted["code"], "message" => scripted.fetch("message", scripted["code"]),
                     "category" => "request", "details" => details } }
    end

    def reply(op, body)
      case op
      when "engine/hello"
        { "protocol-version" => 1, "engine" => { "name" => "scripted", "version" => "0.0.0" },
          "capabilities" => @script.fetch("capabilities", {}) }
      when "consumer-session/create" then { "session" => "s-1" }
      when "consumer-session/add-interaction" then { "handle" => "i-#{@handles += 1}" }
      when "consumer-session/start-transport" then { "endpoint" => { "kind" => "http", "base-url" => "http://127.0.0.1:1" } }
      when "consumer-session/variants" then { "variants" => @script.fetch("variants",
                                                                          [{ "id" => "base",
                                                                             "label" => "base" }]) }
      when "consumer-session/serve-variant" then { "parts" => @script.dig("served", body["variant"]) }.compact
      when "consumer-session/report-variant" then { "result" => result(body) }
      when "consumer-session/finalise" then finalised(body["write"])
      else {}
      end
    end

    def result(body)
      @script.dig("reports", body["variant"]) ||
        { "variant" => body["variant"], "status" => body["status"] == "passed" ? "verified" : "failed",
          "test" => body.slice("status", "reason") }
    end

    def finalised(write)
      verified = (1..@handles).map { |each| { "handle" => "i-#{each}", "status" => "verified" } }
      { "results" => @script.fetch("results", verified), **@script.slice("refused"),
        **(@script["withhold-contract"] ? {} : { "written" => written(write["path"]) }) }
    end

    # The contract's file, as a real engine's host writes it.
    def written(path)
      contract = @script.fetch("contract") do
        { "$format" => "janus-contract/1", "consumer" => { "name" => CONSUMER },
          "provider" => { "name" => PROVIDER }, "interactions" => [] }
      end
      FileUtils.mkdir_p(File.dirname(path))
      File.binwrite(path, @script.fetch("contract-text") { "#{JSON.generate(contract)}\n" })
      path
    end
  end
end
