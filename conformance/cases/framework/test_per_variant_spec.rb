# frozen_string_literal: true

require "json"
require "net/http"
require "pact_janus/rspec"

# framework/test-per-variant, under RSpec: `each_variant` makes each variant the engine selects an example of
# its own. The client reads shippedAt as if it were always there, so the variant without it fails its own
# example, the base passes, and the withheld contract fails the group.
RSpec.describe "the orders client" do
  extend PactJanus::Shapes

  janus = use_janus(consumer: "web-app", provider: "orders-api")

  get_order = janus.interaction("get an order")
                   .request(method: "GET", path: "/orders/42")
                   .response(status: 200, body: { id: integer(42),
                                                  shippedAt: optional(string("2026-07-30")) })

  each_variant(get_order) do |mock|
    order = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))
    expect(order["shippedAt"]).not_to be_nil, "shippedAt is missing"
  end
end
