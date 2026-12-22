# frozen_string_literal: true

# The pact gem's HTTP builder, as a suite written with it uses it: what it says of a request and a reply,
# and what the mock then serves.

require "pact/rspec"
require "json"
require "net/http"

RSpec.describe "the orders API", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "orders-api"

  def http(mock, request, headers = {}, body = nil)
    verb, target = request.split
    uri = URI(mock.url)
    asked = Net::HTTPGenericRequest.new(verb, !body.nil?, true, target, headers)
    Net::HTTP.start(uri.host, uri.port) { |client| client.request(asked, body) }
  end

  it "reads an order" do
    new_interaction
      .given("the shop is open")
      .given("order 7 exists", id: 7, open: true)
      .upon_receiving("a request for order 7")
      .with_request(method: :get, path: "/orders/7", headers: { "Accept" => "application/json" })
      .will_respond_with(status: 200, headers: { "X-Trace" => match_any_string("t-1") },
                         body: { id: match_any_integer(7), lines: [{ sku: "book" }], note: nil })
      .execute do |mock|
        reply = http(mock, "GET /orders/7", { "Accept" => "application/json" })
        expect(reply.code).to eq("200")
        expect(reply["Content-Type"]).to eq("application/json")
        expect(reply["X-Trace"]).to eq("t-1")
        expect(JSON.parse(reply.body)).to eq("id" => 7, "lines" => [{ "sku" => "book" }], "note" => nil)
      end
  end

  it "sends an order" do
    new_interaction("a new order")
      .with_request(method: "POST", path: "/orders",
                    headers: { Authorization: match_any_string("Bearer a"), "X-Channel" => "web" },
                    body: { sku: match_type_of("book"), count: 1 })
      .will_respond_with(status: 201)
      .execute do |mock|
        headers = { "Authorization" => "Bearer b", "X-Channel" => "web", "Content-Type" => "application/json" }
        expect(http(mock, "POST /orders", headers, '{"sku":"pen","count":1}').code).to eq("201")
      end
  end

  it "searches the orders" do
    new_interaction("a search")
      .with_request(method: :get, path: "/orders", query: { q: "a b", size: match_any_integer(10) })
      .will_respond_with(status: 200, body: match_each({ id: match_any_integer(7) }))
      .execute do |mock|
        expect(JSON.parse(http(mock, "GET /orders?q=a+b&size=25").body)).to eq([{ "id" => 7 }])
      end
  end

  it "filters by more than one tag" do
    new_interaction("a search by tags")
      .with_request(method: :get, path: "/orders", query: [{ tag: "a" }, { tag: match_regex(/\w/, "b") }])
      .will_respond_with(status: 200, body: '{"orders": []}')
      .execute do |mock|
        expect(JSON.parse(http(mock, "GET /orders?tag=a&tag=c").body)).to eq("orders" => [])
      end
  end

  # What the pact gem did not do, or did otherwise, and its migration note says is done here.

  it "asks for any order by its path" do
    new_interaction("a request for any order")
      .with_request(method: :get, path: match_regex(%r{/orders/\d+}, "/orders/1"))
      .will_respond_with(status: 204)
      .execute { |mock| expect(http(mock, "GET /orders/22").code).to eq("204") }
  end

  it "sends lists of values" do
    new_interaction("lists of values")
      .with_request(method: :get, path: "/orders", query: { tag: %w[a b] }, headers: { "X-Tags" => %w[c d] })
      .will_respond_with(status: 204)
      .execute { |mock| expect(http(mock, "GET /orders?tag=a&tag=b", { "X-Tags" => "c, d" }).code).to eq("204") }
  end

  it "reads a plain list" do
    new_interaction("a plain list")
      .with_request(method: :get, path: "/ids")
      .will_respond_with(status: 200, body: [1, 2])
      .execute { |mock| expect(http(mock, "GET /ids").body).to eq("[1,2]") }
  end

  it "reads a text body as text" do
    new_interaction("a note")
      .with_request(method: :post, path: "/note", headers: { "Content-Type" => "text/plain" }, body: "hello")
      .will_respond_with(status: 200, headers: { "Content-Type" => "text/plain" }, body: "noted")
      .execute do |mock|
        expect(http(mock, "POST /note", { "Content-Type" => "text/plain" }, "hello").body).to eq("noted")
      end
  end

  it "takes a reference" do
    new_interaction("a referenced request")
      .reference("jira", "ticket", "SHOP-1")
      .with_request(method: :get, path: "/referenced")
      .will_respond_with(status: 204)
      .execute { |mock| expect(http(mock, "GET /referenced").code).to eq("204") }
  end
end

RSpec.describe "an API with an older pact", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "legacy-api", opts: { pact_specification: "2.0.0", pact_dir: "pacts/legacy" }

  it "records what an older pact says" do
    new_interaction("an older request")
      .given("an item exists", id: 1)
      .with_request(method: :get, path: "/items/1")
      .will_respond_with(status: 200, body: { id: match_type_of(1) })
      .execute { |mock| Net::HTTP.get(URI("#{mock.url}/items/1")) }
    expect(File).to exist("pacts/legacy/ruby-web-app-legacy-api.janus.json")
  end
end
