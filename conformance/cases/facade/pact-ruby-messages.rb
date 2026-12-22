# frozen_string_literal: true

# The pact gem's message builder: a message handed to the test as its payload and its metadata, and recorded
# when the test that took it passes.

require "pact/rspec"

# What sbmt-outbox names its headers, for a test that has it.
module Sbmt
  module Outbox
    class OutboxItem
      OUTBOX_HEADER_NAME = "outbox-name"
      IDEMPOTENCY_HEADER_NAME = "idempotency-key"
      SEQUENCE_HEADER_NAME = "sequence"
      EVENT_TIME_HEADER_NAME = "created-at"
      DISPATCH_TIME_HEADER_NAME = "dispatched-at"
    end
  end
end

RSpec.describe "the pact gem's messages", :pact, pact_entity: :consumer do
  has_message_pact_between "ruby-worker", "orders-events"

  def described = new_interaction(RSpec.current_example.description)

  it "a message with metadata and headers" do
    described
      .given("an order exists", id: 5)
      .with_headers("identity-key" => match_any_string("some-key"))
      .with_header("trace", "abc")
      .with_metadata(topic: match_regex(/.+/, "orders"), key: match_any_string("key"))
      .with_json_contents(id: match_any_integer(5), lines: match_each({ sku: match_any_string("A1") }))
      .execute do |payload, metadata|
        expect(payload).to eq("id" => 5, "lines" => [{ "sku" => "A1" }])
        expect(metadata).to eq("contentType" => "application/json", "topic" => "orders", "key" => "key",
                               "headers" => { "identity-key" => "some-key", "trace" => "abc" })
      end
  end

  it "a type of its own" do
    described
      .with_metadata("contentType" => "application/vnd.orders+json")
      .with_json_contents({ id: 5 })
      .execute { |_, metadata| expect(metadata["contentType"]).to eq("application/vnd.orders+json") }
  end

  it "generated values" do
    described.with_metadata(key: generate_uuid).with_json_contents(id: generate_uuid).execute do |payload, metadata|
      expect([payload["id"], metadata["key"]]).to all(match(/\A#{Pact::Matchers::UUID_REGEX}\z/))
      expect(payload["id"]).not_to eq(metadata["key"])
    end
  end

  it "the headers of an outbox item" do
    described.with_headers(outbox_headers).with_json_contents({ id: 5 }).execute do |_, metadata|
      expect(metadata["headers"]).to include("outbox-name" => "order_outbox_item", "sequence" => "68")
    end
  end

  it "each state and its parameters" do
    described
      .given("a warehouse")
      .given("an order exists", id: 5, code: "5", to: { city: "Hobart" })
      .with_json_contents({ id: 5 })
      .execute { |payload, _| expect(payload).to eq("id" => 5) }
  end

  it "metadata that is not text" do
    described.with_metadata(attempt: match_any_integer(3)).with_json_contents({ id: 5 }).execute do |_, metadata|
      expect(metadata["attempt"]).to eq(3)
    end
  end

  it "a list" do
    described.with_json_contents([1, 2]).execute { |payload, _| expect(payload).to eq([1, 2]) }
  end
end

RSpec.describe "a message test that fails", :pact, pact_entity: :consumer do
  has_message_pact_between "ruby-auditor", "orders-events"

  it "a test that raises" do
    message = new_interaction("an audit").with_json_contents({ id: 5 })
    message.execute { raise "the worker read the audit wrongly" }
  end

  it "a second execute" do
    interaction = new_interaction("an audit of an order").with_json_contents({ id: 5 })
    2.times { interaction.execute { nil } }
  end
end
