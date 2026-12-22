# frozen_string_literal: true

require "date"
require "net/http"
require "rack"
require "timeout"
require "tmpdir"
require_relative "conformance/scripted_engine"

# What a Ruby test does that no other language's does: blocks it can leave, exceptions that are not
# StandardErrors, Symbols, and threads.
RSpec.describe PactJanus::Janus do
  include PactJanus::Shapes

  let(:variants) { [{ "id" => "base", "label" => "base" }, { "id" => "s=absent", "label" => "no status" }] }
  let(:scripted) { Conformance::ScriptedEngine.new({ "variants" => variants }) }
  let(:janus) do
    described_class.new(consumer: "web-app", provider: "orders-api", contract_dir: @dir, engine: lambda {
      scripted
    })
  end
  let(:order) do
    janus.interaction("get an order").request(method: "GET", path: "/orders/42").response(status: 200)
  end

  around do |example|
    Dir.mktmpdir { |dir| (@dir = dir) && example.run }
  end

  def reports = scripted.ops.count("consumer-session/report-variant")

  describe "#execute" do
    it "needs a block" do
      expect { janus.execute(order) }.to raise_error(ArgumentError, /block/)
    end

    it "fails a variant whose assertion fails, though that is no StandardError, and runs the others" do
      ran = []
      failed = nil
      expect do
        janus.execute(order) do |_, variant|
          ran << variant.to_s
          expect(variant.id).to eq("s=absent")
        end
      end.to raise_error(PactJanus::VariantsFailedError) { |error| failed = error }
      expect(ran).to eq(["base", "no status [s=absent]"])
      expect(failed.message).to start_with("1 of 2 variants failed for 'get an order':\n  ✗ base\n")
        .and include("ExpectationNotMetError")
      expect(failed.cause).to be_a(RSpec::Expectations::ExpectationNotMetError)
      expect(reports).to eq(2)
    end

    it "passes on a Timeout around it, rather than take it for the variant's failure" do
      expect { Timeout.timeout(0.05) { janus.execute(order) { sleep 5 } } }.to raise_error(Timeout::Error)
      expect(reports).to eq(0)
    end

    it "passes on the process ending" do
      expect { janus.execute(order) { exit 7 } }.to raise_error(SystemExit)
      expect(reports).to eq(0)
    end

    it "reports nothing for a variant whose block was left" do
      expect(janus.execute(order) { break :left }).to eq(:left)
      expect(reports).to eq(0)
    end

    it "reports a failure whose message is bytes" do
      expect { janus.execute(order) { raise "not \xFF text".b } }
        .to raise_error(PactJanus::VariantsFailedError, /RuntimeError: not \uFFFD text/)
      reported = scripted.body_of("consumer-session/report-variant")
      expect(reported["reason"]).to eq("RuntimeError: not \uFFFD text")
    end

    it "is a suite's tests' on several threads, with one engine between them", :engine do
      suite = described_class.new(consumer: "web-app", provider: "orders-api", contract_dir: @dir)
      threads = (1..4).map do |number|
        Thread.new do
          interaction = suite.interaction("get order #{number}").request(method: "GET",
                                                                         path: "/orders/#{number}")
          interaction.response(status: 200, body: { id: number, note: optional(string("urgent")) })
          suite.execute(interaction) do |mock|
            body = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/#{number}")))
            raise "the wrong order" unless body["id"] == number
          end
        end
      end
      threads.each(&:join)
      contract = JSON.parse(File.read(suite.finalise.contract_file))
      expect(contract["interactions"].map { |each| each["description"] }).to eq((1..4).map { |n|
        "get order #{n}"
      })
    end
  end

  describe "a message's body" do
    # The Drift team's case (Documentation/feedback/): a multipart message a consumer parses.
    it "is the octets a multipart parser reads", :engine do
      suite = described_class.new(consumer: "test-runner", provider: "case-publisher", contract_dir: @dir)
      type = "multipart/form-data; boundary=BUNDLE"
      cases = { headers: { "content-type" => "text/plain" }, filename: "cases.yaml",
                body: regex(/marker:\s*v1/, "marker: v1") }
      bundle = suite.message("a test case bundle").contents(metadata: { contentType: type },
                                                            body: content(
                                                              type, { testcase: [cases] }
                                                            ))
      read = nil
      suite.execute(bundle) do |message|
        read = Rack::Multipart.parse_multipart({ "CONTENT_TYPE" => message.content_type,
                                                 "CONTENT_LENGTH" => message.body.bytesize.to_s,
                                                 "rack.input" => StringIO.new(message.body) })
      end
      expect(read.dig("testcase", :filename)).to eq("cases.yaml")
      expect(read.dig("testcase", :tempfile).read).to eq("marker: v1")
      expect(suite.finalise.contract_file).to end_with("test-runner-case-publisher.janus.json")
    end
  end

  describe "what a test may write" do
    it "is a name as a Symbol or a String" do
      written = janus.interaction("x").response(body: { id: 1, "note" => nil }).to_h
      expect(written.dig("parts", "response", "body", "members").keys).to eq(%w[id note])
    end

    it "is one name once" do
      expect do
        janus.interaction("x").response(body: { :id => 1,
                                                "id" => 2 })
      end.to raise_error(ArgumentError, /'id' is given twice/)
      expect { janus.interaction("x").request(headers: { "Accept" => "a", accept: "b" }) }
        .to raise_error(ArgumentError, /'accept' is already declared/)
    end

    it "is null, which is not leaving a body out" do
      expect(janus.interaction("x").response(body: nil).to_h.dig("parts", "response"))
        .to eq({ "body" => { "shape" => "equality", "example" => nil } })
      expect(janus.interaction("x").response(status: 204).to_h.dig("parts",
                                                                   "response").keys).to eq(["status"])
    end

    it "is a combination to exclude as a Hash or as pairs" do
      as_hash = janus.interaction("x").exclude({ status: "SHIPPED", shippedAt: "absent" }, "it is dated")
      as_pairs = janus.interaction("x").exclude([%w[status SHIPPED], %w[shippedAt absent]], "it is dated")
      expect(as_hash.to_h).to eq(as_pairs.to_h)
    end

    [:SHIPPED, Date.new(2026, 1, 1), Rational(3, 2), Float::NAN, Object.new].each do |value|
      it "is not a #{value.class} where JSON has no value for it" do
        expect { json({ status: value }) }.to raise_error(TypeError, /not a JSON value/)
        expect { string(value) }.to raise_error(TypeError, /not a JSON value/)
        expect do
          janus.interaction("x").given("a state", when: [value])
        end.to raise_error(TypeError, /not a JSON value/)
      end
    end

    it "is a Regexp with what its pattern may hold, and none of its flags" do
      expect(regex(%r{\A/orders/é\d+\z}, "/orders/é1").to_h["pattern"]).to eq("\\A/orders/é\\d+\\z")
      { "i" => /a/i, "m" => /a/m, "x" => /a/x, "n" => /a/n }.each do |flag, pattern|
        expect { regex(pattern, "a") }.to raise_error(ArgumentError, /flags \(#{flag}\)/)
      end
    end
  end

  it "resolves a component's file against the working directory, and no other reference" do
    file = { name: "csv", source: { kind: "file", reference: "components/csv.wasm" } }
    rooted = { name: "xml", source: { kind: "file", reference: "/components/xml.wasm" } }
    remote = { name: "oci", source: { kind: "oci", reference: "ghcr.io/example/oci:1" } }
    suite = described_class.new(consumer: "a", provider: "b", contract_dir: @dir, engine: -> { scripted },
                                components: [file, rooted, remote])
    suite.execute(suite.interaction("x")) { nil }
    sent = scripted.body_of("consumer-session/create").dig("config", "components")
    expect(sent.map { |each| each.dig("source", "reference") })
      .to eq([File.absolute_path("components/csv.wasm"), "/components/xml.wasm", "ghcr.io/example/oci:1"])
  end
end
