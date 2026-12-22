# frozen_string_literal: true

require "json"
require "net/http"
require "pact_janus/rspec"

# framework/withheld-contract-fails-the-suite, under RSpec: one example's client crashes on the variant
# without `shippedAt`, so that example fails, the other passes, and the integration's after(:context) fails
# the group with the contract the engine withheld.
RSpec.describe "the orders client" do
  extend PactJanus::Shapes

  janus = use_janus(consumer: "web-app", provider: "orders-api")

  get_order = janus.interaction("get an order")
                   .request(method: "GET", path: "/orders/42")
                   .response(status: 200, body: { id: integer(42),
                                                  shippedAt: optional(string("2026-07-30")) })

  delete_order = janus.interaction("delete an order")
                      .request(method: "DELETE", path: "/orders/42")
                      .response(status: 204)

  it "reads when an order shipped" do
    janus.execute(get_order) do |mock|
      order = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))
      expect(order["shippedAt"][0, 4]).to eq("2026")
    end
  end

  it "deletes an order" do
    janus.execute(delete_order) do |mock|
      response = Net::HTTP.start(URI(mock.url).host, URI(mock.url).port) { |http| http.delete("/orders/42") }
      expect(response.code).to eq("204")
    end
  end
end
