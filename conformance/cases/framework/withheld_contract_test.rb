# frozen_string_literal: true

require "json"
require "minitest/autorun"
require "net/http"
require "pact_janus/minitest"

# framework/withheld-contract-fails-the-suite, under Minitest: one test's client crashes on the variant
# without `shippedAt`, so that test fails, the other passes, and the integration fails the run with the
# contract the engine withheld.
class OrdersClientTest < Minitest::Test
  extend PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"

  GET_ORDER = janus.interaction("get an order")
                   .request(method: "GET", path: "/orders/42")
                   .response(status: 200, body: { id: integer(42),
                                                  shippedAt: optional(string("2026-07-30")) })

  DELETE_ORDER = janus.interaction("delete an order")
                      .request(method: "DELETE", path: "/orders/42")
                      .response(status: 204)

  def test_reads_when_an_order_shipped
    janus.execute(GET_ORDER) do |mock|
      order = JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))
      assert_equal "2026", order["shippedAt"][0, 4]
    end
  end

  def test_deletes_an_order
    janus.execute(DELETE_ORDER) do |mock|
      response = Net::HTTP.start(URI(mock.url).host, URI(mock.url).port) { |http| http.delete("/orders/42") }
      assert_equal "204", response.code
    end
  end
end
