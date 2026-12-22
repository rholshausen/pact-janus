# frozen_string_literal: true

# The pact gem's generators: a fresh value in each reply, and one example in the contract however often the
# suite runs.

require "pact/rspec"
require "json"
require "net/http"

RSpec.describe "the pact gem's generators", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "generators-api"

  # The bodies the mock serves for two requests, for one a generator describes.
  def served(body)
    new_interaction(RSpec.current_example.description)
      .with_request(method: :get, path: "/value")
      .will_respond_with(status: 200, body:)
      .execute { |mock| Array.new(2) { JSON.parse(Net::HTTP.get(URI("#{mock.url}/value"))) } }
  end

  it "random values" do
    first, second = served({ i: generate_random_int(min: 1, max: 1_000_000), d: generate_random_decimal(digits: 8),
                             s: generate_random_string(size: 12), b: generate_random_boolean })
    expect(first["i"]).to be_between(1, 1_000_000)
    expect(first["d"]).to be_a(Float)
    expect(first["s"].size).to eq(12)
    expect(first["b"]).to be(true).or be(false)
    expect(first["s"]).not_to eq(second["s"])
  end

  it "random digits" do
    first, second = served({ h: generate_random_hexadecimal(digits: 8) })
    expect(first["h"]).to match(/\A\h{8}\z/)
    expect(first).not_to eq(second)
  end

  it "identifiers and times" do
    first, second = served({ id: generate_uuid, given: generate_uuid(example: "00000000-0000-4000-8000-000000000001"),
                             d: generate_date(format: "yyyy-MM-dd", example: "2020-05-21"), t: generate_time,
                             dt: generate_datetime(format: "yyyy-MM-dd'T'HH:mm:ss") })
    expect(first["id"]).to match(/\A#{Pact::Matchers::UUID_REGEX}\z/)
    expect(first["id"]).not_to eq(second["id"])
    expect(first["dt"]).to match(/\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\z/)
  end

  it "values from a provider state" do
    new_interaction("values from a provider state")
      .given("an order", id: 5)
      .with_request(method: :get, path: generate_from_provider_state(expression: "/orders/${id}", example: "/orders/5"))
      .will_respond_with(status: 200, body: { id: generate_from_provider_state(expression: "${id}", example: "5") })
      .execute { |mock| expect(JSON.parse(Net::HTTP.get(URI("#{mock.url}/orders/5")))).to eq("id" => "5") }
  end

  it "a generator inside a matcher" do
    first, second = served(match_each({ id: generate_uuid }))
    expect(first.first["id"]).to match(/\A#{Pact::Matchers::UUID_REGEX}\z/)
    expect(first).not_to eq(second)
  end
end
