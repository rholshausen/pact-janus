# frozen_string_literal: true

require "json"
require "socket"

module Conformance
  # A live case's provider, on the loopback interface: the routes the case gives it, and 404 for any other.
  class LiveProvider
    def initialize(script)
      @routes = script["routes"]
      @server = TCPServer.new("127.0.0.1", 0)
      @thread = Thread.new do
        loop { @server.accept.tap { |socket| serve(socket) }.close }
      rescue IOError
        nil # stopped
      end
    end

    def url = "http://127.0.0.1:#{@server.local_address.ip_port}"

    def stop
      @server.close
      @thread.join
    end

    private

    def serve(socket)
      line, *fields = socket.gets("\r\n\r\n").split("\r\n")
      headers = fields.to_h { |field| field.split(": ", 2).then { |name, value| [name.downcase, value] } }
      socket.read(headers["content-length"].to_i)
      method, target = line.split
      status, reply, body = answer(method, target.split("?").first, headers)
      reply = { "Content-Length" => body.bytesize, "Connection" => "close", **reply }
      socket.write("HTTP/1.1 #{status} -\r\n", *reply.map do |name, value|
        "#{name}: #{value}\r\n"
      end, "\r\n", body)
    end

    def answer(method, path, headers)
      route = @routes.find { |each| each["method"] == method && each["path"] == path }
      return [404, {}, ""] unless route
      return [401, {}, ""] if route.fetch("require-headers", {}).any? do |name, value|
        headers[name.downcase] != value
      end

      [route["status"], route.fetch("headers", {}), route.key?("body") ? JSON.generate(route["body"]) : ""]
    end
  end
end
