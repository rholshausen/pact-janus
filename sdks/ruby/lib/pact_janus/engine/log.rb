# frozen_string_literal: true

require "json"

module PactJanus
  # Where the engine's log and the SDK's own lines go (ADR 0061): the test's Logger when it gave one, each
  # engine event at its own level, and otherwise standard error, from +warn+ up.
  # @api private
  class Log
    LEVELS = { "ERROR" => :error, "WARN" => :warn, "INFO" => :info }.freeze

    def initialize(logger)
      @logger = logger
    end

    def forwards? = !@logger.nil?

    def debug(text) = @logger&.debug("pact-janus: #{text}")

    def warn(text)
      line = "pact-janus: #{text}"
      @logger ? @logger.warn(line) : $stderr.puts(line)
    end

    # What the engine is told to log: as much as the Logger shows, unless +RUST_LOG+ already says.
    def engine_environment
      environment = forwards? ? { "JANUS_LOG_FORMAT" => "json" } : {}
      environment["RUST_LOG"] = level if ENV.fetch("RUST_LOG", "").strip.empty?
      environment
    end

    # Logs each line of the engine's standard error, on a thread that ends when the engine does.
    def forward(errors)
      Thread.new do
        errors.each_line { |line| event(line.chomp) }
      ensure
        errors.close
      end
    end

    private

    def level
      return "warn" unless @logger

      %w[debug info warn error].find { |level| @logger.public_send(:"#{level}?") } || "off"
    end

    # An event as +target: message key=value+. A line that is not one, a crash say, is standard error's.
    def event(line)
      event = JSON.parse(line)
      fields = event.fetch("fields", {}).reject { |name, _| name.start_with?("log.") }
      said = [fields.delete("message"), *fields.map { |name, value| "#{name}=#{value}" }].compact.join(" ")
      @logger.public_send(LEVELS.fetch(event.fetch("level"), :debug), "#{event["target"]}: #{said}")
    rescue JSON::ParserError, KeyError, NoMethodError, TypeError
      $stderr.puts(line) unless line.empty?
    end
  end
  private_constant :Log
end
