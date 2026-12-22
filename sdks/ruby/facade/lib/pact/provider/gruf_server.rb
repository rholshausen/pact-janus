# frozen_string_literal: true

require "socket"

module Pact
  module Provider
    # The provider's gRPC services, served by Gruf on the loopback interface while it is verified.
    class GrufServer
      START_TIMEOUT_SEC = 10
      STOP_TIMEOUT_SEC = 15

      attr_reader :port

      # +port+ is 0 for a free one. With no +services+, those the application's controllers are bound to.
      def initialize(services:, port:)
        unless defined?(::Gruf)
          raise LoadError, "a gRPC provider is served by Gruf: add it to the Gemfile, and require it"
        end

        @port = port.zero? ? free_port : port
        ::Gruf.server_binding_url = "127.0.0.1:#{@port}"
        @server = ::Gruf::Server.new(::Gruf.server_options)
        services.each { |service| @server.add_service(service) }
        @thread = Thread.new { @server.start! }
        return if @server.server.wait_till_running(START_TIMEOUT_SEC)

        raise Pact::Error, "the gRPC server did not start on #{::Gruf.server_binding_url}"
      end

      def stop
        @server.server.stop
        @thread.join(STOP_TIMEOUT_SEC) || @thread.kill
      end

      private

      # Gruf does not say which port it was given.
      def free_port = TCPServer.open("127.0.0.1", 0) { |server| server.local_address.ip_port }
    end
  end
end
