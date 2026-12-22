# frozen_string_literal: true

require "json"

module PactJanus
  # A frame pipe to a +janus-engine+ process: a frame at a time over its standard input and output, each
  # behind a +Content-Length+ header (engine-protocol spec §3.2). The engine ends when its input does, so
  # one never outlives the process that started it.
  # @api private
  class Subprocess
    # How long an engine has to end by itself, in seconds.
    GRACE = 2

    FORKED = "this process was forked from the one that started janus-engine, and two cannot share one: " \
             "start it after the fork, by calling execute in a test and not each_variant as its file loads"

    # Starts +command+, or else what +JANUS_ENGINE+ names, or else the engine this SDK was released with,
    # fetched if this machine has not run it before.
    def self.start(command, log)
      return new(command.to_s, "engine:", log) if command

      named = ENV.fetch("JANUS_ENGINE", "")
      named.empty? ? new(Release.resolve, nil, log) : new(named, "JANUS_ENGINE", log)
    end

    # +source+ is what named +command+, which an error says, or +nil+ for the pinned release.
    def initialize(command, source, log)
      @lock = Mutex.new
      @started_by = Process.pid
      child_in, @stdin = IO.pipe(binmode: true)
      @stdout, child_out = IO.pipe(binmode: true)
      errors, child_err = IO.pipe if log.forwards?
      streams = { in: child_in, out: child_out, err: child_err }.compact
      # The pair is a program and its name: no shell reads it.
      @process = Process.detach(Process.spawn(log.engine_environment, [command, command], streams))
      @logging = log.forward(errors) if errors
    rescue SystemCallError => e
      [@stdin, @stdout, errors].compact.each(&:close)
      raise EngineNotStartedError, Release.not_started(command, source, e)
    ensure
      [child_in, child_out, child_err].compact.each(&:close)
    end

    # One frame out, and its answer in: the next response, whatever its id, since the engine answers a frame
    # it cannot read with an error that names none (engine-protocol spec §4.4). Another type of frame answers
    # nothing (§4.5). An exchange that is cut short, by a Timeout say, leaves the stream at an unknown
    # place, so every later one fails.
    def exchange(frame)
      @lock.synchronize do
        raise EmbeddingError, @broken if @broken
        raise EmbeddingError, FORKED if @started_by != Process.pid

        @broken = "an earlier exchange with janus-engine was interrupted"
        write(frame)
        answer = read until answer&.type == "response"
        @broken = nil
        answer
      end
    rescue SystemCallError, IOError
      raise EmbeddingError, @broken = exited
    end

    # Ends the engine, which exits when its input does. One still waiting on a provider or a broker, when a
    # run was cut short, is not waited for: nothing it could answer has a reader.
    def close
      @stdin.close
      @stdout.close
      unless @process.join(GRACE)
        Process.kill(:KILL, @process.pid)
        @process.join
      end
      @logging&.join
    rescue Errno::ESRCH
      nil # it has just ended
    end

    private

    def write(frame)
      body = JSON.generate(frame.to_h, max_nesting: 0)
      @stdin.write("Content-Length: #{body.bytesize}\r\n\r\n", body)
      @stdin.flush
    end

    def read
      header = @stdout.gets("\r\n\r\n") or raise EOFError
      length = header[/^Content-Length:\s*(\d+)\s*$/i, 1]
      raise EmbeddingError, @broken = "janus-engine sent a frame with no Content-Length" unless length

      body = @stdout.read(length.to_i)
      raise EOFError unless body&.bytesize == length.to_i

      Generated::Protocol::ResponseFrame.read(JSON.parse(body.force_encoding(Encoding::UTF_8),
                                                         max_nesting: 0))
    end

    def exited
      status = @process.join(5)&.value
      how = status ? " (#{status.to_s.sub(/\Apid \d+ /, "")})" : ""
      "janus-engine stopped#{how} with a request outstanding"
    end
  end
  private_constant :Subprocess
end
