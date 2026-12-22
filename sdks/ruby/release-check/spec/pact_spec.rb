# frozen_string_literal: true

require "json"
require "net/http"
require "pact/rspec"
require "tmpdir"

# A test written with the pact gem, on the facade a release ships in that gem's place (staged plan S6.1b6a,
# ADR 0142). It is Pact's, so `rspec --tag pact` runs it, and `rspec` does not.
RSpec.describe "a suite written with the pact gem", :pact, pact_entity: :consumer do
  has_http_pact_between "release-check-web", "release-check-orders", opts: { pact_dir: Dir.mktmpdir }

  it "records a contract" do
    new_interaction
      .given("an order exists", id: 42)
      .upon_receiving("get an order")
      .with_request(method: :get, path: "/orders/42")
      .will_respond_with(status: 200, body: { id: match_any_integer(42) })
      .execute { |mock| expect(Net::HTTP.get(URI("#{mock.url}/orders/42"))).to eq('{"id":42}') }
    contract = File.join(pact_config.pact_dir, "release-check-web-release-check-orders.janus.json")
    expect(JSON.parse(File.read(contract))["interactions"].size).to eq(1)
  end
end
