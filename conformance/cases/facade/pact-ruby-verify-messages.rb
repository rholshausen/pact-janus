# frozen_string_literal: true

# The pact gem's provider tests of a message's producer: what a handler is given and answers, a message caught
# from a Kafka client, and a provider of both messages and HTTP.

require "fileutils"
require "json"
require "pact/rspec"

def message(description, content, type: "application/json", states: [], metadata: {}, rules: {})
  { type: "Asynchronous/Messages", description:, providerStates: states,
    contents: { content:, contentType: type, encoded: false }, metadata:, matchingRules: rules }
end

def pact(provider, *interactions)
  FileUtils.mkdir_p("pacts/#{provider}")
  File.write("pacts/#{provider}/worker.json",
             JSON.generate(consumer: { name: "worker" }, provider: { name: provider }, interactions:,
                           metadata: { pactSpecification: { version: "4.0" } }))
  "pacts/#{provider}"
end

# What sbmt-kafka_producer has, for a test that has it.
module Sbmt
  module KafkaProducer
    class OutboxProducer
      def initialize(client:, topic:)
        @client = client
        @topic = topic
      end

      def call(item, payload) = @client.produce_sync(payload:, topic: @topic, key: item.key, headers: item.headers)
    end
  end
end

Item = Struct.new(:payload, :key, :headers, :transports)

# What the states set up, and what the handler of each was given.
ORDERS = {} # rubocop:disable Style/MutableConstant

RSpec.describe "a producer", :pact, pact_entity: :provider do
  keys = { metadata: { key: { matchers: [{ match: "regex", regex: ".*" }] } } }
  message_pact_provider "orders-events", opts: {
    pact_dir: pact("orders-events",
                   message("an order made", { id: 5 }, states: [{ name: "an order", params: { id: 5 } }]),
                   message("an order's note", "left at the door", type: "text/plain"),
                   message("an order moved", { id: 5 }, metadata: { topic: "orders", "identity-key": "k-1" }),
                   message("an order from the outbox", { id: 5 }, metadata: { topic: "orders", key: "5" },
                                                                  rules: keys)),
    message_handlers: {
      "an order made" => lambda do |state|
        ORDERS[:given] = state
        [{ id: ORDERS.fetch(:made), more: true }, {}]
      end
    }
  }

  provider_state("an order") { set_up { |params| ORDERS[:made] = params["id"] } }
  handle_message("an order's note") { ["left at the door", { content_type: "text/plain" }] }
  handle_message("an order moved") do
    with_pact_producer do |client|
      client.produce_async(payload: '{"id":5}', topic: "orders", headers: { "identity-key" => "k-1" })
    end
  end
  handle_message("an order from the outbox") do
    produce_outbox_item(Item.new('{"id":5}', "5", {}, [Struct.new(:topic).new("orders")]))
  end

  after(:context) { expect(ORDERS[:given]).to eq("name" => "an order", "params" => { "id" => 5 }) }
end

RSpec.describe "a producer that answers otherwise", :pact, pact_entity: :provider do
  message_pact_provider "wrong-events", opts: { pact_dir: pact("wrong-events", message("an order", { id: 5 })) }
  handle_message("an order") { [{ id: 6 }, {}] }
end

RSpec.describe "a provider of both", :pact, pact_entity: :provider do
  get = { type: "Synchronous/HTTP", description: "get an order", request: { method: "GET", path: "/orders/5" },
          response: { status: 204 } }
  directory = pact("orders", get, message("an order made", { id: 5 }))
  mixed_pact_provider "orders", opts: {
    http: { app: ->(_) { [204, {}, []] }, pact_dir: directory },
    async: { message_handlers: { "an order made" => ->(_) { [{ id: 5 }, {}] } } }
  }
end
