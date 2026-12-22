# frozen_string_literal: true

require "digest"
require "socket"
require "tmpdir"

# The engine the SDK was released with, fetched from a server on this machine.
RSpec.describe "the pinned engine" do
  let(:release) { PactJanus.const_get(:Release) }
  let(:engine) { "#!/bin/sh\n# an engine\n\xFF".b }
  let(:requests) { Queue.new }
  let(:served) { { status: "200 OK", body: engine } }
  let(:server) { TCPServer.new("127.0.0.1", 0) }
  let(:mirror) { "http://127.0.0.1:#{server.addr[1]}" }

  around do |example|
    Dir.mktmpdir { |dir| (@cache = dir) && example.run }
  end

  before do
    @serving = Thread.new do
      loop do
        client = server.accept
        requests << client.gets
        nil until client.gets == "\r\n"
        client.write("HTTP/1.1 #{served[:status]}\r\nContent-Length: #{served[:body].bytesize}\r\n" \
                     "Connection: close\r\n\r\n", served[:body])
        client.close
      end
    end
  end

  after do
    @serving.kill
    server.close
  end

  def pin(bytes)
    release::Pin.new(repository: "example/janus", version: "1.2.3",
                     sha256: { release.asset => Digest::SHA256.hexdigest(bytes) })
  end

  def resolve(pin) = release.resolve(pin:, cache: @cache, mirror:)

  def files = Dir.glob("**/*", base: @cache).select { |path| File.file?(File.join(@cache, path)) }

  it "is fetched once, checked, and kept as a program" do
    nil
    path = nil
    expect { path = resolve(pin(engine)) }.to output(/fetching janus-engine 1\.2\.3 from/) { |text|
      text
    }
      .to_stderr
    expect(File.binread(path)).to eq(engine)
    expect(File.executable?(path)).to be(true)
    expect { expect(resolve(pin(engine))).to eq(path) }.not_to output.to_stderr
    expect(requests.size).to eq(1)
    expect(requests.pop).to start_with("GET /v1.2.3/#{release.asset} ")
    expect(files).to eq(["1.2.3/#{release.asset}"])
  end

  it "is refused, and nothing kept, when its digest is not the pinned one" do
    expect { expect { resolve(pin("another engine")) }.to output.to_stderr }
      .to raise_error(PactJanus::EngineNotStartedError,
                      /is not the janus-engine that was pinned.*JANUS_ENGINE/m)
    expect(files).to be_empty
  end

  it "is fetched again when the cached file is not it" do
    path = File.join(@cache, "1.2.3", release.asset)
    FileUtils.mkdir_p(File.dirname(path))
    File.binwrite(path, "half an eng")
    expect { resolve(pin(engine)) }.to output.to_stderr
    expect(File.binread(path)).to eq(engine)
  end

  context "when the server does not have it" do
    let(:served) { { status: "404 Not Found", body: "" } }

    it "says what was asked for, and how to get one" do
      expect { expect { resolve(pin(engine)) }.to output.to_stderr }
        .to raise_error(PactJanus::EngineNotStartedError, /#{mirror}.*404.*JANUS_ENGINE_MIRROR/m)
      expect(files).to be_empty
    end
  end

  it "is named for each machine one is released for" do
    expect(release.asset("linux-gnu", "x86_64")).to eq("janus-engine-x86_64-unknown-linux-musl")
    expect(release.asset("linux-musl", "aarch64")).to eq("janus-engine-aarch64-unknown-linux-musl")
    expect(release.asset("darwin23", "arm64")).to eq("janus-engine-aarch64-apple-darwin")
    expect(release.asset("darwin23", "x86_64")).to eq("janus-engine-x86_64-apple-darwin")
    expect(release.asset("mingw32", "x64")).to eq("janus-engine-x86_64-pc-windows-msvc.exe")
    expect(release.asset("mingw32", "aarch64")).to be_nil
    expect(release.asset("solaris2.11", "sparc")).to be_nil
    expect(release::PIN.sha256.keys.size).to eq(5)
  end

  it "is kept where the environment says" do
    expect(release.cache({ "JANUS_ENGINE_CACHE" => "/kept" }, "linux")).to eq("/kept")
    expect(release.cache({ "XDG_CACHE_HOME" => "/xdg" }, "linux")).to eq("/xdg/pact-janus/engines")
    expect(release.cache({ "LOCALAPPDATA" => "C:/local" }, "mingw32")).to eq("C:/local/pact-janus/engines")
    expect(release.mirror(release::PIN, { "JANUS_ENGINE_MIRROR" => "https://mirror.example/janus/" }))
      .to eq("https://mirror.example/janus")
  end
end
