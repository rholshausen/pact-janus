# frozen_string_literal: true

module Pact
  module Consumer
    # The mock a test's block is given. It has none of the FFI's own calls (+matched?+, +mismatches+): the
    # engine says what its mock found once the block has ended, and the test fails with it.
    MockServer = Data.define(:host, :port, :transport, :url) do
      # The mock at +url+, on the +host+ the test named.
      def self.at(url, host)
        port = URI(url).port
        new(host:, port:, transport: "http", url: "http://#{host}:#{port}")
      end
    end
  end
end
