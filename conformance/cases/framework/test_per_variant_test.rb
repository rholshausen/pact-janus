# frozen_string_literal: true

require "json"
require "minitest/autorun"
require "net/http"
require "pact_janus/minitest"

# framework/test-per-variant, under Minitest: `each_variant` makes each variant the engine selects a test of
# its own. The client reads shippedAt as if it were always there, so the variant without it fails its own
# test, the base passes, and the withheld contract fails the run.
class OrdersClientTest < Minitest::Test
  extend PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"

  GET_ORDER = janus.interaction("get an order")
                   .request(method: "GET", path: "/orders/42")
                   .response(status: 200, body: { id: integer(42),
                                                  shippedAt: optional(string("2026-07-30")) })

  each_variant(GET_ORDER) do |mock|
    order = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))
    refute_nil order["shippedAt"], "shippedAt is missing"
  end
end
