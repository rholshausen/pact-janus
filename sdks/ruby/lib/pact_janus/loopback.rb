# frozen_string_literal: true

require "digest"
require "json"
require "securerandom"
require "socket"

module PactJanus
  # The endpoint a verification's handlers are served from (ADR 0055 decision 2): HTTP on 127.0.0.1, at a port
  # the system chooses, for one run. The engine POSTs a hook context to a handler's path and reads its invoke
  # result. Every request must carry the run's token, so no other process can drive the handlers.
  #
  # Ruby has no HTTP server of its own, and the engine is this one's only client, so it reads one request from
  # each connection, its body by +Content-Length+, and closes it.
  # @api private
  class Loopback
    REASONS = { 200 => "OK", 400 => "Bad Request", 401 => "Unauthorized", 404 => "Not Found",
                503 => "Service Unavailable" }.freeze

    # A hook call waiting for the test's thread to run its handler.
    Call = Data.define(:handler, :context, :answered)
    private_constant :Call

    # The +authorization+ header every hook entry carries.
    attr_reader :authorization

    # +handlers+ is a callable for each path, which is given the context and answers the result's JSON.
    def initialize(handlers)
      @handlers = handlers
      @authorization = "Bearer #{SecureRandom.hex(16)}"
      @calls = Queue.new
      @connections = ThreadGroup.new
      @server = TCPServer.new("127.0.0.1", 0)
      @accepting = Thread.new { accept }
    end

    def url(path) = "http://127.0.0.1:#{@server.local_address.ip_port}#{path}"

    # Runs the block on a thread of its own, and each handler the engine calls meanwhile on the caller's: a
    # test's database connection, stubs and thread-locals are its thread's (as ADR 0126 has it in Rust).
    # Answers what the block did, or raises what it raised.
    def serving
      result = error = nil
      run = Thread.new do
        result = yield
      rescue StandardError => e
        error = e
      ensure
        @calls.close
      end
      while (call = @calls.pop)
        call.answered << call.handler.call(call.context)
      end
      run.join
      return result unless error

      # The thread's own frames end at the block, and a test framework looks for the test's line.
      error.set_backtrace([*error.backtrace, *caller])
      raise error
    ensure
      run&.kill&.join
    end

    # Once this returns, the port refuses connections.
    def stop
      @calls.close
      @server.close
      @accepting.join
      @connections.list.each { |connection| connection.kill.join }
    end

    private

    def accept
      loop do
        @connections.add(Thread.new(@server.accept) { |socket| serve(socket) })
      rescue Errno::ECONNABORTED
        next
      end
    rescue IOError, SystemCallError
      nil # stopped
    end

    def serve(socket)
      status, body = answer(socket)
      socket.write("HTTP/1.1 #{status} #{REASONS.fetch(status)}\r\n",
                   ("Content-Type: application/json\r\n" if body),
                   "Content-Length: #{body.to_s.bytesize}\r\nConnection: close\r\n\r\n", body)
    rescue IOError, SystemCallError
      nil # the engine gave up waiting
    ensure
      socket.close
    end

    def answer(socket)
      line, *fields = socket.gets("\r\n\r\n", 65_536).to_s.split("\r\n")
      headers = fields.to_h do |field|
        name, value = field.split(":", 2)
        [name.to_s.downcase, value.to_s.strip]
      end
      body = socket.read(headers["content-length"].to_i.abs).to_s
      return 401 unless same?(headers["authorization"].to_s)

      method, path = line.split
      handler = @handlers[path] if method == "POST"
      return 404 unless handler

      context = JSON.parse(body.force_encoding(Encoding::UTF_8), max_nesting: 0)
      context.is_a?(Hash) ? run(handler, context) : 400
    rescue JSON::ParserError
      400
    end

    def run(handler, context)
      answered = Queue.new
      @calls << Call.new(handler:, context:, answered:)
      [200, answered.pop]
    rescue ClosedQueueError
      503
    end

    # In time that does not say how much of it is right.
    def same?(given) = Digest::SHA256.digest(given) == Digest::SHA256.digest(authorization)
  end
  private_constant :Loopback
end
