# frozen_string_literal: true

module Pact
  module Provider
    # A Rack application served on the loopback interface, by WEBrick, while a provider is verified.
    class HttpServer
      # +port+ is 0 for a free one.
      def initialize(app:, port:)
        servlet = handler
        started = Queue.new
        @server = WEBrick::HTTPServer.new(BindAddress: "127.0.0.1", Port: port, AccessLog: [],
                                          Logger: WEBrick::Log.new($stderr, WEBrick::BasicLog::WARN),
                                          StartCallback: -> { started << true })
        @server.mount("/", servlet, app)
        @thread = Thread.new { @server.start }
        started.pop
      end

      def port = @server.listeners.first.local_address.ip_port

      def stop
        @server.shutdown
        @thread.join
      end

      private

      # Rack's own before Rack 3, and then the rackup gem's.
      def handler
        require "webrick"
        require "rackup/handler/webrick"
        ::Rackup::Handler::WEBrick
      rescue LoadError
        begin
          require "rack"
          require "rack/handler/webrick"
        rescue LoadError
          raise LoadError, "serving the provider's app needs the rackup gem, which Rack 3 does not bring: " \
                           "add `gem \"rackup\"` to the Gemfile"
        end
        ::Rack::Handler::WEBrick
      end
    end
  end
end
