# frozen_string_literal: true

require "json"
require "net/http"
require "pact_janus/rspec"
require "socket"
require "tmpdir"

# A Ruby SDK release, depended on and used as a user would (staged plan S6.1b5, ADR 0141): a consumer test
# records a contract against the engine's mock, and a provider test verifies that contract against a provider
# it serves. Nothing names an engine, so the SDK fetches the one it was released with. release-sdk.yml runs
# this outside the repository, with an empty JANUS_ENGINE_CACHE, before anything is published, and again
# against the published tag.
CONTRACTS = Dir.mktmpdir("pact-janus-release-check")
RSpec.configure { |config| config.after(:suite) { FileUtils.remove_entry(CONTRACTS) } }

RSpec.describe "a consumer of the release" do
  include PactJanus::Shapes

  use_janus consumer: "release-check-web", provider: "release-check-orders", contract_dir: CONTRACTS

  it "records a contract" do
    expect(ENV.fetch("JANUS_ENGINE", "")).to eq("") # nothing names an engine
    get_order = janus.interaction("get an order")
                     .given("an order exists", id: 42, noted: PactJanus.when_variant("note", "present"))
                     .request(method: "GET", path: "/orders/42")
                     .response(status: 200, body: { id: integer(42), note: optional(string("urgent")) })
    janus.execute(get_order) do |mock|
      order = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))
      expect(order["id"]).to eq(42)
    end
  end
end

# After the group above, whose contract is written when it ends.
RSpec.describe "a provider of the release" do
  before(:context) do
    @orders = {}
    @server = TCPServer.new("127.0.0.1", 0)
    @serving = Thread.new { loop { answer(@server.accept) } }
  end

  after(:context) do
    @serving.kill.join
    @server.close
  end

  def answer(socket)
    order = @orders[socket.gets("\r\n\r\n")[%r{\AGET /orders/(\d+) }, 1].to_i]
    body = JSON.generate(order || {})
    socket.write("HTTP/1.1 #{order ? 200 : 404} -\r\nContent-Type: application/json\r\n",
                 "Content-Length: #{body.bytesize}\r\nConnection: close\r\n\r\n", body)
    socket.close
  end

  it "verifies the contract" do
    verifier = PactJanus::Verifier.new(
      provider_url: "http://127.0.0.1:#{@server.local_address.ip_port}",
      pacts: File.join(CONTRACTS, "release-check-web-release-check-orders.janus.json")
    )
    noted = []
    verifier.state("an order exists") do |params|
      noted << params["noted"]
      @orders[params["id"]] = { id: params["id"], note: ("fragile" if params["noted"]) }.compact
    end
    expect(verifier.verify.status).to eq("verified")
    expect(noted).to contain_exactly(true, false)
  end

  # Fetched into the cache it was given.
  it "ran the engine the release pins, and no other" do
    cache = ENV.fetch("JANUS_ENGINE_CACHE") { skip "JANUS_ENGINE_CACHE names no cache" }
    versions = Dir.children(cache)
    expect(versions.size).to eq(1)
    expect(Dir.children(File.join(cache, versions.first))).to contain_exactly(start_with("janus-engine-"))
  end
end
