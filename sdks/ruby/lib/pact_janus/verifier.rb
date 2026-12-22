# frozen_string_literal: true

require "json"

module PactJanus
  # What a run that did not fail came to, and what {VerificationFailedError} carries of one that did.
  # +status+ is <tt>"verified"</tt>, <tt>"filtered"</tt> or <tt>"failed"</tt>, the engine's word. +summary+ is
  # its last event, +results+ each variant's result and +warnings+ each warning, all Hashes as it sent them.
  VerificationResult = Data.define(:status, :summary, :results, :warnings)

  # A provider's verification (behavioural spec 'verifier'): where the provider is, what to verify it against,
  # and the handlers that set it up. Building one starts nothing; {#verify} is one run.
  class Verifier
    P = Generated::Protocol
    Op = P::Vocabulary::RequestFrameOp
    Kind = P::Vocabulary::EventKind
    private_constant :P, :Op, :Kind

    # How long one poll of the run's events may wait. An empty answer means nothing happened within it.
    POLL_WAIT_MS = 10_000
    private_constant :POLL_WAIT_MS

    # A handler, as the hook entry the engine is given and the callable that answers its calls.
    Handler = Data.define(:point, :entry, :answer) do
      def path = "/#{point}/#{entry["name"]}"
    end
    private_constant :Handler

    # One of +pacts+, +broker+ and +urls+ says what to verify. The documents the engine reads are keyed as
    # the protocol spells them, and passed as given.
    # - +pacts+: the path of a Janus contract or a v1-v4 pact, or several.
    # - +broker+: the pacts a Pact Broker selects: <tt>{ url: "https://broker", provider: "orders-api" }</tt>.
    # - +urls+: pacts by URL.
    # - +options+: the run's: <tt>{ "provider-version": "1.2.0", publish: { ... } }</tt>.
    # - +transport+: the HTTP transport's options: <tt>{ headers: { ... } }</tt>.
    # - +config+: the path of a project's +verifier.janus.yaml+, whose hooks run before this verifier's.
    # - +plugin_bridge+: the path of +janus-plugin-bridge+, instead of +JANUS_PLUGIN_BRIDGE+'s.
    # - +components+, +logger+, +engine+: as {Janus#initialize} takes them.
    def initialize(provider_url:, pacts: nil, broker: nil, urls: nil, options: {}, transport: {}, config: nil,
                   components: nil, plugin_bridge: nil, logger: nil, engine: nil)
      @provider_url = provider_url.to_s
      @sources = { pacts:, broker:, urls: }.compact
      @options = Document.plain(options)
      @transport = Document.plain(transport)
      @config = config
      @components = Declarations.components(components)
      @plugin_bridge = plugin_bridge
      @log = Log.new(logger)
      @engine = engine
      @handlers = []
      @named = Hash.new(0)
    end

    # Sets the provider up for the provider state +name+, with the state's parameters, a Hash with String
    # keys. A Hash the block returns is the state's values, for a pact's +ProviderState+ generators, and
    # anything else is none. +teardown+, a callable, is given the same parameters after the interaction.
    # Either raises {StateUnsupportedError} to say that this provider cannot be in the state.
    def state(name, teardown: nil, &setup)
      raise ArgumentError, "state('#{name}') runs a block to set it up, and was given none" unless setup

      entry = { "name" => named("state"), "when" => { "state" => name } }
      handle("state-setup", entry) { |context| state_result(setup, context) }
      handle("state-teardown", entry) { |context| state_result(teardown, context) } if teardown
      self
    end

    # Changes each request before it is sent. The block is given the request, a Hash of its slots
    # (<tt>"method"</tt>, <tt>"path"</tt>, <tt>"headers"</tt>, whose values are Arrays), and returns it
    # changed, or +nil+ to change nothing. A slot the request does not have, as one with no headers, is not in
    # the Hash. Only the slots +changes+ names are changed.
    def request_filter(changes: ["headers"], &filter)
      raise ArgumentError, "request_filter runs a block on each request, and was given none" unless filter

      changes = Array(changes).map(&:to_s)
      paths = changes.map { |slot| "parts.request.#{slot}" }
      entry = { "name" => named("request-filter"), "changes" => paths }
      handle("before-request", entry) { |context| filter_result(filter, changes, context) }
      self
    end

    # Produces the message of the interaction +description+: a block that returns a {ProducedMessage}. It is
    # given what asks for it, a Hash with the +description+, the +providerStates+ and any +request+.
    def message(description, &produce)
      raise ArgumentError, "message('#{description}') runs a block, and was given none" unless produce

      entry = { "name" => named("message"), "when" => { "interaction" => description },
                "changes" => ["parts"] }
      handle("produce-message", entry) { |context| message_result(produce, context) }
      self
    end

    # Verifies the provider, printing the run's report, and answers its {VerificationResult}. Raises
    # {VerificationFailedError} when the provider failed. A run some of whose interactions were filtered out
    # passes, and its status says so.
    def verify
      result = run(source)
      result.status == "failed" ? raise(VerificationFailedError, result) : result
    end

    private

    # Names the n-th handler of its kind.
    def named(kind) = "#{kind}-#{@named[kind] += 1}"

    def handle(point, entry, &result)
      @handlers << Handler.new(point:, entry:, answer: ->(context) { answer(result, context) })
    end

    # What a handler came to, as the JSON of an invoke result. A block left by a +return+ would end the test,
    # which would pass with nothing verified, so that is an error of its own.
    def answer(result, context)
      raised = false
      answered = attempt(result, context)
    rescue Exception # rubocop:disable Lint/RescueException
      raised = true
      raise
    ensure
      unless answered || raised
        raise LocalJumpError, "a handler's block was left by a return, a throw or a Timeout, so the " \
                              "provider is not verified: end a block early with next"
      end
    end

    # What a block raised is its handler's failure, an assertion included.
    def attempt(result, context)
      JSON.generate(result.call(context), max_nesting: 0)
    rescue *PASSED_ON
      raise
    rescue Exception => e # rubocop:disable Lint/RescueException
      JSON.generate(outcome("failed", "handler-failed", e))
    end

    def outcome(outcome, code, error)
      { "outcome" => outcome, "error" => { "code" => code, "message" => Report.text(error.message) } }
    end

    def state_result(handler, context)
      values = handler.call(context.dig("state", "params") || {})
      { "outcome" => "ok", "values" => (values if values.is_a?(Hash)) }.compact
    rescue StateUnsupportedError => e
      outcome("unsupported", "state-unsupported", e)
    end

    def filter_result(filter, changes, context)
      request = (context.dig("parts", "request") || {}).transform_values { |slot| slot["content"] }
      slots = request.keys | changes
      returned = filter.call(request)
      return { "outcome" => "ok" } if returned.nil?

      # A block's last line is what it returns, so one that ends by changing a header returns that header.
      returned = Literal.members(returned) { |value| value } if returned.is_a?(Hash)
      unless returned.is_a?(Hash) && returned.keys.intersect?(slots)
        raise TypeError, "a request filter returns the request it changed, or nil to change nothing, and " \
                         "this one returned #{returned.is_a?(Hash) ? "another Hash" : "a #{returned.class}"}"
      end

      changed = returned.slice(*changes)
      { "outcome" => "ok",
        "changes" => changed.to_h { |slot, content| ["parts.request.#{slot}", { "content" => content }] } }
    end

    def message_result(produce, context)
      message = produce.call(context.dig("interaction", "pact-message", "request") || {})
      unless message.is_a?(ProducedMessage)
        raise TypeError, "a message's block returns a PactJanus::ProducedMessage, and this one returned " \
                         "#{message.class}"
      end
      { "outcome" => "ok", "changes" => { "parts" => { "message" => message.slots } } }
    end

    # The one source, with each file's text as it is, unparsed (ADR 0063).
    def source
      unless @sources.size == 1
        raise ArgumentError, "a Verifier needs exactly one of pacts, broker and urls, and has " \
                             "#{@sources.empty? ? "none" : @sources.keys.join(" and ")}"
      end
      return { kind: @sources.keys.first.to_s, **@sources.values.first } unless @sources.key?(:pacts)

      { kind: "inline", contracts: Array(@sources[:pacts]).map { |path| text(path) } }
    end

    def text(path)
      text = File.binread(path).force_encoding(Encoding::UTF_8)
      text.valid_encoding? ? text : raise(ArgumentError, "#{path} is not UTF-8 text, so it is no pact")
    end

    def run(source)
      engine = Engine.start(@engine, @log)
      config = load_config(engine) if @config
      loopback = Loopback.new(@handlers.to_h { |handler| [handler.path, handler.answer] }) if @handlers.any?
      request = P::Verify.new(source:, target: target(config, loopback), options:)
      loopback ? loopback.serving { follow(engine, request) } : follow(engine, request)
    ensure
      loopback&.stop
      engine&.close
    end

    def load_config(engine)
      engine.call(Op::CONFIG_LOAD, P::Load.new(path: File.absolute_path(@config))).config.to_h
    end

    def target(config, loopback)
      components = [*config&.fetch("components", nil), *@components]
      { transports: [{ transport: "http", options: { **@transport, "base-url" => @provider_url } }],
        components: (components if components.any?),
        hooks: (hooks(config || {}, loopback) if config || loopback) }.compact
    end

    # The configuration's entries at each point, then the handlers' (ADR 0055).
    def hooks(config, loopback)
      points = (config["hooks"] || {}).transform_values(&:dup)
      @handlers.each do |handler|
        run = { "kind" => "http", "url" => loopback.url(handler.path),
                "headers" => { "authorization" => loopback.authorization } }
        (points[handler.point] ||= []) << handler.entry.merge("run" => run)
      end
      { "version" => config["version"] || 1, "hooks" => points }
    end

    # The run's options, with its report asked for (ADR 0059) and a named plugin bridge declared (ADR 0112),
    # unless they say otherwise themselves.
    def options
      program = [@plugin_bridge.to_s, ENV.fetch("JANUS_PLUGIN_BRIDGE", "")].find { |each| !each.empty? }
      bridge = program ? { "plugin-bridge" => Declarations.plugin_bridge(program) } : {}
      { "report" => {}, **bridge, **@options }
    end

    # Starts the run and reads its events to the last, printing the report as it arrives.
    def follow(engine, request)
      stream = engine.call(Op::VERIFICATION_VERIFY, request).stream
      results = []
      warnings = []
      reported = false
      poll = P::Poll.new(streams: [stream], wait_ms: POLL_WAIT_MS)
      loop do
        engine.call(Op::EVENTS_POLL, poll).events.each do |event|
          case event.kind
          when Kind::VERIFICATION_INTERACTION_RESULT then results << event.payload
          when Kind::VERIFICATION_WARNING then warnings << event.payload
          when Kind::VERIFICATION_REPORT then reported = $stdout.write(event.payload["text"], "\n")
          end
          next unless event.last

          $stdout.write("\n") if reported # sets the report apart from what the test framework prints next
          return VerificationResult.new(status: event.payload["status"], summary: event.payload,
                                        results:, warnings:)
        end
      end
    end
  end
end
