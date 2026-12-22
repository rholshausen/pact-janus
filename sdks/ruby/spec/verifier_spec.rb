# frozen_string_literal: true

require "socket"
require "timeout"
require "tmpdir"
require_relative "conformance/live_provider"
require_relative "conformance/scripted_engine"

# What a Ruby provider test does that no other language's does: handlers that are blocks, which can be left,
# return whatever their last line is, and share the thread of the test.
RSpec.describe PactJanus::Verifier do
  around do |example|
    Dir.mktmpdir { |dir| (@dir = dir) && example.run }
  end

  let(:pact) do
    { consumer: { name: "web-app" }, provider: { name: "orders-api" },
      interactions: [{ description: "get an order",
                       providerStates: [{ name: "an order exists", params: { id: 42 } }],
                       request: { method: "GET", path: "/orders/42" },
                       response: { status: 200, headers: { "Content-Type" => "application/json" },
                                   body: { id: 42 } } }],
      metadata: { pactSpecification: { version: "3.0.0" } } }
  end
  let(:pacts) { File.join(@dir, "pact.json").tap { |path| File.write(path, JSON.generate(pact)) } }

  # The handler's own invoke result, from an engine that calls the one hook the test declares.
  def invoked(point, hook, context = {})
    engine = Conformance::ScriptedEngine.new({ "invoke" => [{ "point" => point, "hook" => hook,
                                                              "context" => context }] })
    verifier = described_class.new(provider_url: "http://127.0.0.1:1", pacts:, engine: -> { engine })
    yield verifier
    verifier.verify
    engine.invocations.first["result"]
  end

  def filtered(&)
    invoked("before-request", "request-filter-1",
            { parts: { request: { headers: { content: {} } } } }) do |verifier|
      verifier.request_filter(&)
    end
  end

  describe "a handler" do
    it "runs on the test's thread" do
      ran = nil
      invoked("state-setup", "state-1") { |verifier| verifier.state("a") { ran = Thread.current } }
      expect(ran).to be(Thread.current)
    end

    it "fails by an assertion, though that is no StandardError" do
      result = invoked("state-setup", "state-1") { |verifier| verifier.state("a") { expect(1).to eq(2) } }
      expect(result).to include("outcome" => "failed")
      expect(result.dig("error", "message")).to include("expected: 2")
    end

    it "fails with a message that is bytes" do
      result = invoked("state-setup", "state-1") do |verifier|
        verifier.state("a") do
          raise "not \xFF text".b
        end
      end
      expect(result.dig("error", "message")).to eq("not \uFFFD text")
    end

    it "fails when what it returns has no JSON" do
      result = invoked("state-setup", "state-1") { |verifier| verifier.state("a") { { token: "\xFF".b } } }
      expect(result).to include("outcome" => "failed")
    end

    it "ends early with next" do
      result = invoked("state-setup", "state-1") { |verifier| verifier.state("a") { next } }
      expect(result).to eq({ "outcome" => "ok" })
    end

    it "is a block, and is asked for" do
      verifier = described_class.new(provider_url: "http://127.0.0.1:1")
      expect { verifier.state("a") }.to raise_error(ArgumentError, /block/)
      expect { verifier.request_filter }.to raise_error(ArgumentError, /block/)
      expect { verifier.message("a") }.to raise_error(ArgumentError, /block/)
    end
  end

  describe "a state's block" do
    it "returns values only as a Hash, so its last line may be anything else" do
      result = invoked("state-setup", "state-1") { |verifier| verifier.state("a") { Object.new } }
      expect(result).to eq({ "outcome" => "ok" })
    end

    it "may write its values as Ruby does" do
      result = invoked("state-setup", "state-1") { |verifier| verifier.state("a") { { status: :open } } }
      expect(result["values"]).to eq({ "status" => "open" })
    end
  end

  describe "a request filter's block" do
    it "says so when its last line is a header, and not the request" do
      result = filtered { |request| request["headers"]["authorization"] = ["Bearer t"] }
      expect(result["error"]["message"]).to match(/returns the request it changed.*returned a Array/)
      result = filtered { |request| request["headers"].merge!("authorization" => ["Bearer t"]) }
      expect(result["error"]["message"]).to match(/returned another Hash/)
    end

    it "may name a slot by a Symbol, but not one slot twice" do
      result = filtered { |_| { headers: { accept: ["a"] } } }
      expect(result["changes"]).to eq({ "parts.request.headers" => { "content" => { "accept" => ["a"] } } })
      result = filtered { |request| request.merge(headers: {}) }
      expect(result["error"]["message"]).to include("'headers' is given twice")
    end
  end

  describe "a message's block" do
    def produced(&)
      invoked("produce-message", "message-1") { |verifier| verifier.message("a", &) }
    end

    def octets(body)
      result = produced { PactJanus::ProducedMessage.new(body:) }
      result.dig("changes", "parts", "message", "body", "content").unpack1("m")
    end

    it "gives a binary String's octets, another String's UTF-8, and any other value's JSON" do
      expect(octets("\xFF\x00".b)).to eq("\xFF\x00".b)
      expect(octets("é".encode("ISO-8859-1"))).to eq("é".b)
      expect(octets({ id: 42, note: nil })).to eq('{"id":42,"note":null}')
    end

    it "says so when it returns the payload alone, or one JSON has no value for" do
      expect(produced { { id: 42 } }.dig("error", "message")).to include("PactJanus::ProducedMessage")
      result = produced { PactJanus::ProducedMessage.new(body: { at: Time.now }) }
      expect(result.dig("error", "message")).to include("not a JSON value")
    end
  end

  describe "#verify" do
    # A provider that has the order only once the state's handler has made it.
    def against(orders)
      provider = Conformance::LiveProvider.new({ "routes" => orders })
      yield described_class.new(provider_url: provider.url, pacts:)
    ensure
      provider&.stop
    end

    def quietly(&block) = expect(&block).to output(/./).to_stdout

    it "verifies a provider the handlers set up, and answers what the engine said", :engine do
      orders = []
      result = nil
      against(orders) do |verifier|
        verifier.state("an order exists", teardown: lambda { |params|
          orders.reject! do |each|
            each["path"].end_with?(params["id"].to_s)
          end
        }) do |params|
          orders << { "method" => "GET", "path" => "/orders/#{params["id"]}", "status" => 200,
                      "headers" => { "Content-Type" => "application/json" }, "body" => { id: params["id"] } }
        end
        expect { result = verifier.verify }.to output(/get an order.*VERIFIED/m).to_stdout
      end
      expect(result.status).to eq("verified")
      expect(result.results.map { |each| each.dig("interaction", "description") }).to eq(["get an order"])
      expect(orders).to be_empty
    end

    it "raises what failed, with the test's own line in its backtrace", :engine do
      against([]) do |verifier|
        quietly do
          expect { verifier.verify }.to raise_error(PactJanus::VerificationFailedError) { |error|
            expect(error.message).to match(/verification failed:\n  ✗ get an order \[base\]\n      .*status/)
            expect(error.failures.size).to eq(1)
            expect(error.backtrace.join("\n")).to include(File.basename(__FILE__))
          }
        end
      end
    end

    it "says why a handler stopped a variant", :engine do
      against([]) do |verifier|
        verifier.state("an order exists") { raise "the database is down" }
        quietly do
          expect { verifier.verify }.to raise_error(PactJanus::VerificationFailedError,
                                                    /state-1: the database is down \[handler-failed\]/)
        end
      end
    end

    it "raises the engine's error with the test's own line in its backtrace" do
      engine = Conformance::ScriptedEngine.new({ "errors" => { "events/poll" => { "code" => "internal" } } })
      verifier = described_class.new(provider_url: "http://127.0.0.1:1", pacts:, engine: -> { engine })
      verifier.state("a") { nil }
      expect { verifier.verify }.to raise_error(PactJanus::EngineError) { |error|
        expect(error.backtrace.join("\n")).to include(File.basename(__FILE__))
      }
      expect(engine).to be_closed
    end

    it "does not let a return in a handler end the test as if it had passed", :engine do
      left = lambda do |verifier|
        verifier.state("an order exists") { return :left }
        verifier.verify
      end
      against([]) do |verifier|
        expect do
          left.call(verifier)
        end.to output.to_stdout.and raise_error(LocalJumpError, /left by a return.*is not verified/)
      end
    end

    # What a run given two seconds comes to, once its engine, its endpoint and its threads are gone. The
    # engine has been run once before they start, since this may be the first test to fetch it.
    def cut_short(verifier)
      PactJanus.const_get(:Engine).start(nil, PactJanus.const_get(:Log).new(nil)).close
      threads = Thread.list
      started = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      raised = nil
      expect do
        Timeout.timeout(2) { verifier.verify }
      rescue Timeout::Error, LocalJumpError => e
        raised = e
      end.to output.to_stdout
      expect(Process.clock_gettime(Process::CLOCK_MONOTONIC) - started).to be < 6
      expect((Thread.list - threads).size).to be <= 1 # Timeout's own
      raised
    end

    it "passes on a Timeout around it while the provider is answering", :engine do
      silent = TCPServer.new("127.0.0.1", 0)
      url = "http://127.0.0.1:#{silent.local_address.ip_port}"
      verifier = described_class.new(provider_url: url, pacts:).state("an order exists") { nil }
      expect(cut_short(verifier)).to be_a(Timeout::Error)
    ensure
      silent.close
    end

    # The Timeout Ruby 3.2 ships leaves a block as a throw does, which nothing tells from a return.
    it "ends at a Timeout in a handler, too", :engine do
      against([]) do |verifier|
        verifier.state("an order exists") { sleep 20 }
        by_throw = !defined?(Timeout::ExitException)
        expect(cut_short(verifier)).to be_a(by_throw ? LocalJumpError : Timeout::Error)
      end
    end

    it "is refused, with no engine started, for a file it cannot read" do
      engine = Conformance::ScriptedEngine.new({})
      missing = described_class.new(provider_url: "", pacts: "#{@dir}/none.json", engine: -> { engine })
      expect { missing.verify }.to raise_error(Errno::ENOENT)
      File.binwrite("#{@dir}/latin.json", "{\"a\":\"\xE9\"}".b)
      latin = described_class.new(provider_url: "", pacts: ["#{@dir}/latin.json"], engine: -> { engine })
      expect { latin.verify }.to raise_error(ArgumentError, /not UTF-8/)
      expect(engine.ops).to be_empty
    end
  end
end
