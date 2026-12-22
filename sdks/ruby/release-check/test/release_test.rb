# frozen_string_literal: true

require "json"
require "minitest/autorun"
require "net/http"
require "pact_janus/minitest"
require "tmpdir"

# A Ruby SDK release's other integration, used as a Minitest suite uses it (ADR 0140): a contract is written
# after the run, or the run fails.
class ReleaseTest < Minitest::Test
  include PactJanus::Shapes

  use_janus consumer: "release-check-cli", provider: "release-check-orders",
            contract_dir: Dir.mktmpdir("pact-janus-release-check")

  def test_a_consumer_test_records_a_contract
    get_order = janus.interaction("get an order")
                     .request(method: "GET", path: "/orders/42")
                     .response(status: 200, body: { id: integer(42) })
    janus.execute(get_order) do |mock|
      assert_equal 42, JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/42")))["id"]
    end
  end
end
