# frozen_string_literal: true

require "json"

module PactJanus
  # A message the provider emits and the consumer receives, from {Janus#message} (ADR 0068).
  class Message
    include Chain

    # Declares the message delivered: +metadata+, a Hash of names to templates, and +body+, which is JSON
    # unless {Shapes#content} names another type.
    def contents(metadata: ABSENT, body: ABSENT) = message_part("message", metadata, body)

    # Declares the request a synchronous message answers, as {#contents} does the message.
    def request(metadata: ABSENT, body: ABSENT) = message_part("request", metadata, body)

    private

    def transport = { "kind" => "message", "mode" => "emissive" }

    def message_part(part, metadata, body)
      slots = {}
      slots["metadata"] = Literal.compile(metadata) unless metadata.equal?(ABSENT)
      return declare(part, slots) if body.equal?(ABSENT)

      slots["body"], media_type = body_slot(body)
      declare(part, slots, media_type || "application/json")
    end
  end

  # A message a provider produced: what {Verifier#message}'s block returns, and
  # {ShapeRecorder#observe_message} records. Give +body+ as the provider writes it: a binary String is its
  # octets, and any other String is sent as UTF-8. A Hash, an Array or another JSON value is written as JSON.
  # Without a +content_type+ the engine reads the body's type from the metadata, and else from its octets.
  ProducedMessage = Data.define(:body, :content_type, :metadata) do
    def initialize(body:, content_type: nil, metadata: {}) = super

    # @api private Its slots, as a +produce-message+ hook answers them.
    def slots
      typed = content_type ? { "contentType" => content_type } : {}
      { "metadata" => { "content" => typed.merge(Document.plain(metadata)) },
        "body" => { "content" => [octets].pack("m0"), "encoded" => "base64",
                    "content-type" => content_type }.compact }
    end

    private

    def octets
      return JSON.generate(Literal.data(body), max_nesting: 0) unless body.is_a?(String)

      body.encoding == Encoding::BINARY ? body : body.encode(Encoding::UTF_8)
    end
  end

  # What a message test is handed: the message the engine delivered for the running variant.
  class ReceivedMessage
    # The body's octets, a binary String: empty when the message has none.
    attr_reader :body
    # The body's media type, or +nil+ when it has none.
    attr_reader :content_type
    # The message's metadata: a Hash, empty when it has none.
    attr_reader :metadata
    # A synchronous message's request, the message the consumer sends, or +nil+.
    attr_reader :request

    # @api private Read from what the engine answers +serve-variant+ with.
    def initialize(part, request = nil)
      body = part["body"]
      @body = (body ? ReceivedMessage.octets(body) : "").b.freeze
      @content_type = body&.content_type
      metadata = part["metadata"]&.content
      @metadata = metadata.is_a?(Hash) ? metadata : {}
      @request = request
    end

    # The body as UTF-8 text.
    def text = body.dup.force_encoding(Encoding::UTF_8)

    # The body read as JSON.
    def json = JSON.parse(text)

    # Neither the body nor the metadata, which may hold a credential.
    def inspect = "#<#{self.class} #{content_type || "no content type"}, #{body.bytesize} bytes>"

    # @api private A slot's octets: base64 decoded, text as it is, and any other value as its JSON text.
    def self.octets(slot)
      case [slot.encoded, slot.content]
      in ["base64", String => content] then content.unpack1("m")
      in ["text", String => content] then content
      in [_, content] then JSON.generate(content)
      end
    end
  end
end
