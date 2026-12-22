# frozen_string_literal: true

require_relative "engine/release"
require_relative "engine/pin"
require_relative "engine/log"
require_relative "engine/subprocess"

module PactJanus
  # The engine as the rest of the SDK sees it: one call per operation, answered with its result's type or
  # raised as an {EngineError}. A frame pipe carries the frames: anything with +exchange+, which answers a
  # +RequestFrame+ with its +ResponseFrame+, and +close+.
  # @api private
  class Engine
    P = Generated::Protocol
    Op = P::Vocabulary::RequestFrameOp

    # The only protocol version this SDK speaks (engine-protocol spec §5).
    PROTOCOL_VERSION = 1

    # What each operation this SDK sends answers.
    RESULTS = {
      Op::ENGINE_HELLO => P::HelloResult,
      Op::CONSUMER_SESSION_CREATE => P::CreateResult,
      Op::CONSUMER_SESSION_ADD_INTERACTION => P::AddInteractionResult,
      Op::CONSUMER_SESSION_ADD_PACT_INTERACTION => P::AddPactInteractionResult,
      Op::CONSUMER_SESSION_START_TRANSPORT => P::StartTransportResult,
      Op::CONSUMER_SESSION_VARIANTS => P::VariantsResult,
      Op::CONSUMER_SESSION_SERVE_VARIANT => P::ServeVariantResult,
      Op::CONSUMER_SESSION_REPORT_VARIANT => P::ReportVariantResult,
      Op::CONSUMER_SESSION_FINALISE => P::FinaliseResult,
      Op::EVENTS_POLL => P::PollResult,
      Op::CONFIG_LOAD => P::LoadResult,
      Op::VERIFICATION_VERIFY => P::VerifyResult,
      Op::PROVIDER_SHAPE_SESSION_CREATE => P::StartRecordingResult,
      Op::PROVIDER_SHAPE_SESSION_OBSERVE => P::ObserveResponseResult,
      Op::PROVIDER_SHAPE_SESSION_FINALISE => P::FinaliseRecordingResult
    }.freeze

    # Starts what an +engine:+ option names: an executable's path, a callable that answers a frame pipe, or
    # with +nil+ the engine {Subprocess.start} finds.
    def self.start(option, log) = new(option.respond_to?(:call) ? option.call : Subprocess.start(option, log))

    # Agrees the protocol with the engine behind +pipe+, which is closed if they cannot.
    def initialize(pipe)
      @pipe = pipe
      @ids = 0
      @lock = Mutex.new
      agreed = hello.protocol_version
      return if agreed == PROTOCOL_VERSION

      raise EmbeddingError,
            "the engine agreed protocol version #{agreed}, and this SDK speaks only #{PROTOCOL_VERSION}"
    rescue StandardError
      pipe.close
      raise
    end

    # Sends +op+ with +body+. +context+ says what it was about, in an error's message.
    def call(op, body, context = nil)
      id = "r-#{@lock.synchronize { @ids += 1 }}"
      response = @pipe.exchange(P::RequestFrame.new(type: "request", id:, op:, body:))
      raise EngineError.new(response.error, context) if response.error

      RESULTS.fetch(op).read(response.ok || {})
    end

    def close = @pipe.close

    private

    # The SDK writes the engine's contract as its text (ADR 0063) and reports every variant it runs, so
    # that the engine holds the suite's verdict (ADR 0064).
    def hello
      call(Op::ENGINE_HELLO, P::Hello.new(
                               protocol_versions: [PROTOCOL_VERSION],
                               host: { name: "pact-janus-ruby", version: VERSION },
                               capabilities: { "contract-text" => {}, "test-verdicts" => {} }
                             ))
    end
  end
  private_constant :Engine
end
