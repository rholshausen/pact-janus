# frozen_string_literal: true

# The pact gem's provider tests against a Pact Broker: what it is asked for its pacts, and the results it is
# sent. The broker is a stand-in that keeps each request it had.

require "json"
require "webrick"
require "pact/rspec"

# A broker with one pact of the provider's, or with none.
class Broker
  attr_reader :requests, :url

  def initialize(pacts: ["/pacts/web"])
    @pacts = pacts
    @requests = []
    @server = WEBrick::HTTPServer.new(BindAddress: "127.0.0.1", Port: 0, AccessLog: [],
                                      Logger: WEBrick::Log.new(File::NULL))
    @url = "http://127.0.0.1:#{@server.config[:Port]}"
    @server.mount_proc("/") { |request, response| answer(request, response) }
    @thread = Thread.new { @server.start }
  end

  def answer(request, response)
    body = request.body && JSON.parse(request.body)
    @requests << [request.request_method, request.path, request["authorization"], body]
    response["Content-Type"] = "application/hal+json"
    response.status = request.path == "/results" ? 201 : 200
    response.body = JSON.generate(document(request.path))
  end

  def document(path)
    case path
    when "/" then links("pb:provider-pacts-for-verification": "/for/{provider}")
    when "/provider" then links("pb:branch-version": "/branch/{branch}/{version}",
                                "pb:version-tag": "/tag/{version}/{tag}")
    when %r{\A/for/}
      found = @pacts.map { |href| { _links: { self: { href: "#{url}#{href}" } }, verificationProperties: {} } }
      { _embedded: { pacts: found } }
    when %r{\A/pacts/} then pact
    else {}
    end
  end

  def links(hrefs) = { _links: hrefs.transform_values { |path| { href: "#{url}#{path}" } } }

  def pact
    { consumer: { name: "web" }, provider: { name: "orders-api" },
      interactions: [{ _id: "i-1", description: "get an order", request: { method: "GET", path: "/orders/5" },
                       response: { status: 204 } }],
      metadata: { pactSpecification: { version: "3.0.0" } },
      **links("pb:publish-verification-results": "/results", "pb:provider": "/provider") }
  end

  def asked(path) = @requests.select { |request| request[1].start_with?(path) }

  def stop
    @server.shutdown
    @thread.join
  end
end

APP = ->(_) { [204, {}, []] }

# A suite whose broker is up while it runs, and is looked at after.
def with(broker, &check)
  after(:context) do
    broker.stop
    instance_exec(&check)
  end
end

RSpec.describe "a broker's pacts by selector", :pact, pact_entity: :provider do
  broker = Broker.new
  http_pact_provider "orders-api", opts: {
    app: APP, broker_url: broker.url, broker_username: "ruby", broker_password: "s3cret",
    consumer_version_selectors: [{ mainBranch: true }], enable_pending: true, include_wip_pacts_since: "2026-01-01",
    publish_verification_results: true, provider_version: "1.2.3", provider_version_branch: "main",
    provider_version_tags: ["prod"], provider_build_uri: "https://ci.example/7"
  }
  with(broker) do
    _, _, authorization, asked = broker.asked("/for/orders-api").first
    expect(authorization).to eq("Basic #{["ruby:s3cret"].pack("m0")}")
    expect(asked).to include("consumerVersionSelectors" => [{ "mainBranch" => true }],
                             "includePendingStatus" => true, "includeWipPactsSince" => "2026-01-01",
                             "providerVersionBranch" => "main", "providerVersionTags" => ["prod"])
    _, _, _, result = broker.asked("/results").first
    expect(result).to include("providerApplicationVersion" => "1.2.3", "success" => true,
                              "buildUrl" => "https://ci.example/7")
    expect(broker.asked("/tag/").map { |request| request[1] }).to eq(["/tag/1.2.3/prod"])
    expect(broker.asked("/branch/").map { |request| request[1] }).to eq(["/branch/main/1.2.3"])
  end
end

RSpec.describe "a broker's pacts by tag", :pact, pact_entity: :provider do
  broker = Broker.new
  http_pact_provider "tagged-api", opts: { app: APP, broker_url: broker.url, broker_token: "t0ken",
                                           consumer_version_tags: %w[prod dev] }
  with(broker) do
    _, _, authorization, asked = broker.asked("/for/tagged-api").first
    expect(authorization).to eq("Bearer t0ken")
    expect(asked["consumerVersionSelectors"]).to eq([{ "tag" => "prod", "latest" => true },
                                                     { "tag" => "dev", "latest" => true }])
    expect(broker.asked("/results")).to be_empty
  end
end

RSpec.describe "a pact by its URL", :pact, pact_entity: :provider do
  broker = Broker.new
  http_pact_provider "fetched-api", opts: {
    app: APP, pact_uri: "#{broker.url}/pacts/web", broker_username: "ruby", broker_password: "s3cret",
    publish_verification_results: true, provider_version: "1.2.3"
  }
  with(broker) do
    expect(broker.asked("/pacts/web").first[2]).to eq("Basic #{["ruby:s3cret"].pack("m0")}")
    expect(broker.asked("/results").first[3]).to include("success" => true)
  end
end

RSpec.describe "a broker with no pacts", :pact, pact_entity: :provider do
  broker = Broker.new(pacts: [])
  http_pact_provider "unpublished-api", opts: { app: APP, broker_url: broker.url }
  with(broker) { expect(broker.asked("/for/")).not_to be_empty }
end

RSpec.describe "a broker with no pacts, which is allowed", :pact, pact_entity: :provider do
  broker = Broker.new(pacts: [])
  http_pact_provider "untested-api", opts: { app: APP, broker_url: broker.url, fail_if_no_pacts_found: false }
  with(broker) { expect(broker.asked("/for/")).not_to be_empty }
end
