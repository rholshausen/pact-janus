# frozen_string_literal: true

require "json"
require "minitest/autorun"
require "pact_janus"
require "socket"

# The provider: an order it has not stored is a 404.
class OrdersApi
  attr_reader :orders

  def initialize
    @orders = {}
    @server = TCPServer.new("127.0.0.1", 0)
    @thread = Thread.new { loop { answer(@server.accept) } }
  end

  def url = "http://127.0.0.1:#{@server.local_address.ip_port}"

  def stop
    @thread.kill.join
    @server.close
  end

  private

  def answer(socket)
    order = @orders[socket.gets("\r\n\r\n")[%r{/orders/(\d+)}, 1].to_i]
    body = JSON.generate(order || {})
    socket.write("HTTP/1.1 #{order ? 200 : 404} -\r\nContent-Type: application/json\r\n",
                 "Content-Length: #{body.bytesize}\r\nConnection: close\r\n\r\n", body)
    socket.close
  end
end

# framework/provider-verifies-in-a-test, under Minitest: the provider is started for the test, which verifies
# it, the Verifier serving its state handler for the run.
class OrdersApiTest < Minitest::Test
  def setup = @api = OrdersApi.new
  def teardown = @api.stop

  def test_verifies_the_orders_api
    verifier = PactJanus::Verifier.new(provider_url: @api.url, pacts: "pacts/web-app-orders-api.json")
    verifier.state("an order exists") do |params|
      @api.orders[params["id"]] = { id: params["id"], status: "shipped" }
    end
    assert_equal "verified", verifier.verify.status
  end
end
