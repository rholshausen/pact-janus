# frozen_string_literal: true

module Pact
  module Consumer
    # The mock a test's block is given. It has none of the FFI's own calls (+matched?+, +mismatches+): the
    # engine says what its mock found once the block has ended, and the test fails with it.
    MockServer = Data.define(:host, :port, :transport) do
      def url = "#{transport}://#{host}:#{port}"
    end
    MockServer::TRANSPORT_HTTP = "http"
    MockServer::TRANSPORT_GRPC = "grpc"
  end
end
