# frozen_string_literal: true

require "logger"
require "net/http"
require "stringio"
require "timeout"
require "tmpdir"

# The engine as a process: what it is told, and what a test is told when it does not answer.
RSpec.describe "the engine's process" do
  let(:protocol) { PactJanus::Generated::Protocol }

  def janus(**) = PactJanus::Janus.new(consumer: "web-app", provider: "orders-api", **)

  def executes(janus) = janus.execute(janus.interaction("get an order").request(method: "GET")) { nil }

  # A program that stands in for the engine, written in Ruby.
  def program(source)
    path = File.join(@dir, "engine")
    File.write(path, "#!#{RbConfig.ruby}\n#{source}")
    File.chmod(0o755, path)
    path
  end

  around do |example|
    Dir.mktmpdir { |dir| (@dir = dir) && example.run }
  end

  it "says which setting names a program that does not exist, and how to get one" do
    expect { executes(janus(engine: "/no/such/engine")) }
      .to raise_error(PactJanus::EngineNotStartedError,
                      %r{\Aengine: names /no/such/engine, which does not exist.*leave out}m)
  end

  it "tries again after a start that failed" do
    twice = janus(engine: "/no/such/engine")
    2.times { expect { executes(twice) }.to raise_error(PactJanus::EngineNotStartedError) }
    expect(twice.finalise.contract_file).to be_nil
  end

  # A Windows program is not a script with a first line.
  context "when it goes wrong", if: !Gem.win_platform? do
    it "says how an engine that stopped ended" do
      expect { executes(janus(engine: program("$stdin.gets; exit 3"))) }
        .to raise_error(PactJanus::EmbeddingError,
                        /janus-engine stopped \(exit 3\) with a request outstanding/)
    end

    it "refuses a stream that is not frames" do
      expect { executes(janus(engine: program("$stdin.gets; $stdout.write(\"hello\\r\\n\\r\\n\")"))) }
        .to raise_error(PactJanus::EmbeddingError, /no Content-Length/)
    end

    it "passes over a frame that is not a response" do
      engine = program(<<~RUBY)
        ['{"type":"later"}', '{"type":"response","id":"r-1","error":{"code":"unavailable","message":"no"}}'].each do |body|
          $stdout.write("Content-Length: \#{body.bytesize}\\r\\n\\r\\n\#{body}")
        end
        $stdout.flush
        $stdin.read
      RUBY
      expect { executes(janus(engine:)) }.to raise_error(PactJanus::EngineError, /\Ano \[unavailable\]/)
    end

    it "fails every exchange after one that was interrupted, whose answer would be taken for the next's" do
      log = PactJanus.const_get(:Log).new(nil)
      pipe = PactJanus.const_get(:Subprocess).new(program("$stdin.read"), nil, log)
      frame = protocol::RequestFrame.new(type: "request", id: "r-1", op: "engine/hello", body: {})
      expect { Timeout.timeout(0.2) { pipe.exchange(frame) } }.to raise_error(Timeout::Error)
      expect { pipe.exchange(frame) }.to raise_error(PactJanus::EmbeddingError, /interrupted/)
      pipe.close
    end
  end

  it "carries a document nested deeper than Ruby's JSON reads by default", :engine do
    deep = (1..50).reduce("leaf") { |inner, _| { "in" => inner } }
    suite = janus(contract_dir: @dir)
    order = suite.interaction("get a tree").request(method: "GET", path: "/tree").response(status: 200,
                                                                                           body: deep)
    suite.execute(order) { |mock| Net::HTTP.get(URI("#{mock.url}/tree")) }
    expect(File.read(suite.finalise.contract_file)).to include("leaf")
  end

  it "answers a document nested deeper than the engine reads, rather than wait for ever", :engine do
    deep = (1..150).reduce("leaf") { |inner, _| { "in" => inner } }
    suite = janus(contract_dir: @dir)
    order = suite.interaction("get a tree").request(method: "GET", path: "/tree")
                 .response(status: 200, body: deep)
    expect { suite.execute(order) { nil } }.to raise_error(PactJanus::EngineError, /recursion limit/)
    suite.finalise
  end

  describe "its log", :engine do
    let(:output) { StringIO.new }

    around do |example|
      kept = ENV.delete("RUST_LOG")
      example.run
      ENV["RUST_LOG"] = kept
    end

    def logged(level)
      suite = janus(contract_dir: @dir, logger: Logger.new(output, level:))
      suite.execute(suite.interaction("ping").request(method: "GET",
                                                      path: "/").response(status: 200)) do |mock|
        Net::HTTP.get(URI(mock.url))
      end
      suite.finalise
      output.string
    end

    it "is the test's Logger's, an event at its own level" do
      expect(logged(Logger::DEBUG)).to match(/ INFO -- : janus_engine.*starting/)
        .and match(/DEBUG -- : pact-janus: 'ping' \[base\]: the request matched/)
    end

    it "is no more than the Logger shows" do
      expect(logged(Logger::ERROR)).to eq("")
    end
  end
end
