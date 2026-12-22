# frozen_string_literal: true

module PactMessageHelpers
  module ConsumerHelpers
    # The headers +sbmt-outbox+ gives a message, for +with_headers+.
    def outbox_headers
      raise "Please require sbmt/outbox to use helper" unless defined?(::Sbmt::Outbox)

      item = ::Sbmt::Outbox::OutboxItem
      { item::OUTBOX_HEADER_NAME => match_regex(/(.+?_)*outbox_item/, "order_outbox_item"),
        item::IDEMPOTENCY_HEADER_NAME => match_uuid,
        item::SEQUENCE_HEADER_NAME => match_regex(/\d+/, "68"),
        item::EVENT_TIME_HEADER_NAME => match_iso8601,
        item::DISPATCH_TIME_HEADER_NAME => match_iso8601 }
    end
  end
end

RSpec.configure do |config|
  config.include PactMessageHelpers::ConsumerHelpers, pact_entity: :consumer
end
