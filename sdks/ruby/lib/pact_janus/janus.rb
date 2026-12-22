# frozen_string_literal: true

require "monitor"
require "timeout"

module PactJanus
  # The started mock, as a test sees it: +url+, where the consumer's client points, and +endpoint+, the
  # transport's whole description of itself.
  Mock = Data.define(:url, :endpoint)

  # One variant the engine selected. +descriptor+ is the whole of what the engine said of it.
  Variant = Data.define(:descriptor) do
    def id = descriptor["id"]
    def label = descriptor["label"] || id
    # The point it is at in each dimension, each a Hash with a +dimension+ and a +point+.
    def assignment = descriptor["assignment"] || []
    # <tt>label [id]</tt>, or the id alone when that is its label.
    def to_s = label == id ? id : "#{label} [#{id}]"
  end

  # What {Janus#finalise} answers: every interaction's result, and the contract's file, or +nil+ when nothing
  # was executed.
  Finalised = Data.define(:results, :contract_file)

  # A consumer's tests of one provider (behavioural spec 'janus'): one engine, one session and one contract,
  # opened by the first {#execute} and ended by {#finalise}. Tests on several threads may share one.
  class Janus
    P = Generated::Protocol
    Op = P::Vocabulary::RequestFrameOp
    private_constant :P, :Op

    # How often the mock's exchanges are read while a test's block runs, in seconds.
    POLL_EVERY = 0.1
    private_constant :POLL_EVERY

    # What is not a test's failure, though a block may raise it: the process ending, and a Timeout around the
    # test. An assertion is any other Exception, since RSpec's and Minitest's are not StandardErrors.
    PASSED_ON = [NoMemoryError, SignalException, SystemExit,
                 (Timeout::ExitException if defined?(Timeout::ExitException))].compact.freeze
    private_constant :PASSED_ON

    # An interaction the session has: what running each of its variants needs.
    Added = Data.define(:engine, :session, :handle, :description, :variants, :mock)
    private_constant :Added

    # - +contract_dir+: where the contract is written, beside those of other files' tests, which it merges
    #   with when they are about the same consumer and provider.
    # - +overwrite_contract+: replace the contract's file rather than merge into it.
    # - +components+: the project's declared components, each a Hash as +verifier.janus.yaml+ writes one.
    # - +redaction+: more members to record redacted, or ones not to, by path:
    #   <tt>{ add: ["request.headers.x-api-key"], keep: [] }</tt> (ADR 0074).
    # - +logger+: a Logger, which gets the engine's log and the SDK's. Without one, both go to standard error,
    #   from +warn+ up.
    # - +engine+: the path of a janus-engine to run instead of +JANUS_ENGINE+'s or the pinned one, or a
    #   callable that answers a frame pipe.
    def initialize(consumer:, provider:, contract_dir: "contracts", overwrite_contract: false,
                   components: nil, redaction: nil, logger: nil, engine: nil)
      @config = { consumer: { name: consumer }, provider: { name: provider }, redaction:,
                  components: components&.map { |declaration| resolved(Document.plain(declaration)) } }
      @contract = File.absolute_path("#{consumer}-#{provider}.janus.json", contract_dir.to_s)
      @overwrite = overwrite_contract
      @log = Log.new(logger)
      @source = engine
      @lock = Monitor.new
      @descriptions = {}
      @added = {}
    end

    # Begins an HTTP interaction. +description+ names it in the contract.
    def interaction(description) = Interaction.new(description)

    # Begins a message: one the provider emits and the consumer receives.
    def message(description) = Message.new(description)

    # Runs the block once for each variant of +interaction+ the engine selects, with the {Mock} to call, or
    # for a message the {ReceivedMessage}, and the {Variant}. Every variant runs, whatever the others did.
    # Raises {VariantsFailedError} when the block raised for one, or the engine did not verify it.
    def execute(interaction, &test)
      raise ArgumentError, "execute runs a block for each variant, and was given none" unless test

      added = add(interaction)
      failures = added.variants.filter_map { |variant| run(added, variant, test) }
      return if failures.empty?

      raise VariantsFailedError.new(added.description, failures, added.variants.size),
            cause: failures.first.cause
    end

    # Ends the session and its engine, and has the engine write the contract. Raises {ContractWithheldError}
    # when it wrote none. A suite calls it once, after its last test, whether or not they passed.
    def finalise
      engine, session = @lock.synchronize do
        [@engine, @session].tap do
          @engine = @session = @stream = @mock = nil
        end
      end
      return Finalised.new(results: [], contract_file: nil) unless engine && session

      write = { path: @contract, mode: @overwrite ? "overwrite" : "merge" }
      ended = engine.call(Op::CONSUMER_SESSION_FINALISE, P::Finalise.new(session:, write:))
      return Finalised.new(results: ended.results, contract_file: ended.written) if ended.written
      if ended.contract || ended.contract_text
        raise EmbeddingError,
              too_old("answered with the contract instead of writing it",
                      65)
      end

      raise ContractWithheldError.new(ended.results, ended.refused || [],
                                      @descriptions)
    ensure
      engine&.close
    end

    private

    # Adds the interaction to the session, opening the session and starting its mock if they are not.
    def add(interaction)
      spec = interaction.to_h
      about = "'#{interaction.description}'"
      @lock.synchronize do
        open_session
        added = @engine.call(Op::CONSUMER_SESSION_ADD_INTERACTION,
                             P::AddInteraction.new(session: @session, interaction: spec), about)
        @descriptions[added.handle] = interaction.description
        @mock ||= start_mock unless interaction.is_a?(Message)
        selected = @engine.call(Op::CONSUMER_SESSION_VARIANTS,
                                P::Variants.new(session: @session, handle: added.handle), about)
        variants = selected.variants.map { |descriptor| Variant.new(descriptor.to_h) }
        @added[added.handle] = Added.new(engine: @engine, session: @session, handle: added.handle, variants:,
                                         description: interaction.description,
                                         mock: (@mock unless interaction.is_a?(Message)))
      end
    end

    def open_session
      @engine ||= Engine.new(@source.respond_to?(:call) ? @source.call : Subprocess.start(@source, @log))
      return if @session

      created = @engine.call(Op::CONSUMER_SESSION_CREATE,
                             P::Create.new(events: true, config: @config.compact))
      @session = created.session
      @stream = created.stream
    end

    def start_mock
      started = @engine.call(Op::CONSUMER_SESSION_START_TRANSPORT,
                             P::StartTransport.new(session: @session, transport: "http"))
      Mock.new(url: started.endpoint.fetch("base-url"), endpoint: started.endpoint)
    end

    # Serves the variant, runs the test, and reports what it came to. Answers the failure, or +nil+ when the
    # engine verified the variant: the verdict is the engine's (ADR 0064).
    def run(added, variant, test)
      about = { session: added.session, handle: added.handle, variant: variant.id }
      served = added.engine.call(Op::CONSUMER_SESSION_SERVE_VARIANT, P::ServeVariant.new(**about))
      handed = added.mock || received(served)
      raised = watching(added.engine) { raised_by { test.call(handed, variant) } }
      verdict = raised ? { status: "failed", reason: Report.raised(raised) } : { status: "passed" }
      result = added.engine.call(Op::CONSUMER_SESSION_REPORT_VARIANT,
                                 P::ReportVariant.new(**about, **verdict)).result
      VariantFailure.new(variant:, result:, cause: raised) unless result.status == "verified"
    end

    def raised_by
      yield
      nil
    rescue *PASSED_ON
      raise
    rescue Exception => e # rubocop:disable Lint/RescueException
      e
    end

    def received(served)
      parts = served.parts or raise EmbeddingError, too_old("served a message with no parts", 67)

      request = ReceivedMessage.new(parts["request"]) if parts["request"]
      ReceivedMessage.new(parts["message"] || {}, request)
    end

    # Logs what the mock makes of each request while the block runs, and once more when it ends.
    def watching(engine)
      return yield unless @stream

      stream = @stream
      ended = Queue.new
      watch = Thread.new do
        loop do
          last = ended.pop(timeout: POLL_EVERY)
          engine.call(Op::EVENTS_POLL, P::Poll.new(streams: [stream], wait_ms: 0)).events.each { |event| tell(event) }
          break if last
        end
      rescue Error => e
        @log.warn("could not read the mock's exchanges, so they are not logged: #{e.message}")
      end
      yield
    ensure
      ended&.push(true)
      watch&.join
    end

    def tell(event)
      return unless event.kind == P::Vocabulary::EventKind::CONSUMER_SESSION_EXCHANGE

      said = event.payload
      status = said["status"]
      if status == "unmatched"
        return @log.warn("a request arrived with no variant armed for it, and the mock refused it")
      end

      added = @added[said["handle"]]
      variant = added&.variants&.find { |each| each.id == said["variant"] } || said["variant"]
      outcome = { "matched" => "the request matched", "mismatched" => "the request did not match",
                  "undelivered" => "the request matched, but its reply could not be delivered" }
      about = "'#{added&.description || said["handle"]}' [#{variant}]"
      lines = (said["mismatches"] || []).map do |each|
        "    #{[each["path"], each["message"]].compact.join(": ")}"
      end
      text = ["#{about}: #{outcome.fetch(status, "the request was #{status}")}", *lines].join("\n")
      status == "matched" ? @log.debug(text) : @log.warn(text)
    end

    # A declaration as the engine takes it: a file's path from the root, since the engine resolves none. What
    # has a root is said of the text, as every SDK says it, and not left to File (behavioural spec 'janus').
    def resolved(declaration)
      source = declaration["source"] || {}
      reference = source["reference"]
      rooted = Gem.win_platform? ? %r{\A(?:[/\\]|[A-Za-z]:[/\\])} : %r{\A/}
      return declaration if source["kind"] != "file" || reference.nil? || reference.match?(rooted)

      declaration.merge("source" => source.merge("reference" => File.absolute_path(reference)))
    end

    def too_old(what, adr)
      "the engine #{what}: it is older than ADR #{format("%04d", adr)}, which this SDK needs; " \
        "use the engine it pins"
    end
  end
end
