# frozen_string_literal: true

require "net/http"
require "rack"
require "rack/mock_response"
require "tmpdir"
require_relative "conformance/live_provider"
require_relative "conformance/scripted_engine"

# The responses a Ruby test has, and what a source is called.
RSpec.describe PactJanus::ShapeRecorder do
  include PactJanus::Shapes

  around do |example|
    Dir.mktmpdir { |dir| (@dir = dir) && example.run }
  end

  let(:engine) { Conformance::ScriptedEngine.new({}) }
  let(:source) { "orders" }
  let(:recorder) do
    described_class.new(provider: "orders-api", source:, shape_dir: @dir, evidence_dir: @dir, engine: lambda {
      engine
    })
  end
  let(:operation) { { method: "GET", path: path_template("/orders/{id}") } }

  def recorded(response)
    recorder.observe(operation, response)
    engine.body_of("provider-shape-session/observe").dig("parts", "response")
  end

  it "reads what Net::HTTP answers" do
    route = { "method" => "GET", "path" => "/", "status" => 201, "body" => { id: 1 },
              "headers" => { "Content-Type" => "application/json" } }
    provider = Conformance::LiveProvider.new({ "routes" => [route] })
    slots = recorded(Net::HTTP.get_response(URI("#{provider.url}/")))
    expect(slots["status"]).to eq({ "content" => 201 })
    expect(slots.dig("headers", "content")).to include("content-type" => ["application/json"])
    expect(slots["body"]).to eq({ "content" => ['{"id":1}'].pack("m0"), "encoded" => "base64",
                                  "content-type" => "application/json" })
  ensure
    provider.stop
  end

  it "reads what Rack answers, Rails' tests included" do
    headers = { "content-type" => "text/plain", "set-cookie" => ["a=1", "b=2"] }
    slots = recorded(Rack::MockResponse.new(200, headers, %w[caf é]))
    expect(slots.dig("headers", "content")).to include("set-cookie" => ["a=1", "b=2"])
    expect(slots.dig("body", "content").unpack1("m")).to eq("café".b)
  end

  it "reads a header's field lines from the String Rack 2 joins them in, and keeps an empty one" do
    headers = { "Set-Cookie" => "a=1\nb=2", "X-A" => "", "Content-Length" => 0, "X-B" => nil }
    slots = recorded(PactJanus::RecordedResponse.new(status: 204, headers:))
    expect(slots).to eq({ "status" => { "content" => 204 },
                          "headers" => { "content" => { "set-cookie" => %w[a=1 b=2], "x-a" => [""],
                                                        "content-length" => ["0"] } } })
  end

  it "keeps a body's octets, whatever encoding the framework gave it" do
    body = "\xE9".dup.force_encoding("ISO-8859-1")
    slots = recorded(PactJanus::RecordedResponse.new(status: 200, body:))
    expect(slots.dig("body", "content").unpack1("m")).to eq("\xE9".b)
  end

  it "refuses a body that is not a String, before any engine starts" do
    response = PactJanus::RecordedResponse.new(status: 200, body: ["{}"])
    expect { recorder.observe(operation, response) }.to raise_error(TypeError, /RecordedResponse/)
    expect(engine.ops).to be_empty
  end

  it "needs a source to finish, and ends the engine without one" do
    unnamed = described_class.new(provider: "orders-api", shape_dir: @dir, engine: -> { engine })
    unnamed.observe(operation, PactJanus::RecordedResponse.new(status: 200))
    expect { unnamed.finish }.to raise_error(ArgumentError, /source: __FILE__/)
    expect(engine.ops).not_to include("provider-shape-session/finalise")
    expect(engine).to be_closed
  end

  it "records nothing once it has finished, and finishes once" do
    recorder.observe(operation, PactJanus::RecordedResponse.new(status: 200))
    expect(recorder.finish).to end_with("orders-api.provider-shape.json")
    expect(recorder.finish).to be_nil
    expect { recorder.observe(operation, PactJanus::RecordedResponse.new(status: 200)) }
      .to raise_error(PactJanus::Error, /has finished/)
    expect(engine.ops.count("provider-shape-session/finalise")).to eq(1)
  end

  { __FILE__ => "spec/recorder_spec.rb", "./spec/recorder_spec.rb" => "spec/recorder_spec.rb",
    "orders/../tests" => "orders/../tests" }.each do |given, sent|
    context "with a source of #{given.delete_prefix(Dir.pwd)}" do
      let(:source) { given }

      it "is #{sent}, on every machine" do
        recorder.observe(operation, PactJanus::RecordedResponse.new(status: 200))
        recorder.finish
        expect(engine.body_of("provider-shape-session/finalise").dig("write", "source")).to eq(sent)
      end
    end
  end
end
