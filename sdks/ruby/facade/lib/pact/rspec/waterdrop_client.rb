# frozen_string_literal: true

# Stands in for a WaterDrop client: it keeps the last message it is given to produce.
class PactWaterdropClient
  Report = Data.define(:partition, :offset, :topic_name)

  attr_reader :message

  def produce_async(message) = @message = message

  def produce_sync(message)
    @message = message
    Report.new(partition: 0, offset: 0, topic_name: message[:topic])
  end

  # The message as +handle_message+ answers one: its payload and its metadata.
  def to_pact(content_type: nil)
    [message[:payload],
     { key: message[:key], topic: message[:topic], content_type: }.merge(message[:headers] || {})]
  end
end
