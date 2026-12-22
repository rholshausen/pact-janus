# frozen_string_literal: true

# live/exchange-events-logged, in Ruby: the client asks for the wrong order, and the line the SDK writes to
# standard error says so while the test runs.
require 'net/http'
require 'pact_janus'

RSpec.describe 'a client that asks for the wrong order' do
  let(:janus) { PactJanus::Janus.new(consumer: 'web-app', provider: 'orders-api') }

  after do
    janus.finalise
  rescue PactJanus::ContractWithheldError
    # The variant failed, and the example says so.
  end

  it 'a rejected request is logged' do
    get_order = janus.interaction('get an order').request(method: 'GET', path: '/orders/42').response(status: 200)
    janus.execute(get_order) { |mock| Net::HTTP.get(URI("#{mock.url}/orders/7")) }
  end
end
