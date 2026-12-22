# frozen_string_literal: true

module PactJanus
  # One engine session for the interactions one test of the pact gem's uses (ADR 0142). Each is added as the
  # +pact_ffi+ calls that gem would make, which the engine converts as +janus upgrade+ converts a pact, and
  # armed on one mock or, when it is a message, handed to the test. Once the test has run, its verdict is
  # reported and the contract merged into its file.
  # @api private
  class PactSession
    P = Generated::Protocol
    Op = P::Vocabulary::RequestFrameOp
    private_constant :P, :Op

    # An interaction of the pact gem's: the calls that build it, in order.
    Interaction = Struct.new(:description, :steps)

    # What a test came to: its block's answer, what it raised, and each thing the mock found wanting.
    Outcome = Data.define(:answer, :raised, :problems)

    Added = Data.define(:description, :handle, :variant, :served)
    private_constant :Added

    # The SDK's log, with the engine told to log as much as the test's +log_level+ asks for, and what a
    # conversion lost left out when that is no more than errors.
    class LevelledLog < Log
      def initialize(level)
        super(nil)
        @level = level
      end

      def warn(text) = %w[error off].include?(@level.to_s) || super

      private

      def level = @level ? @level.to_s : super
    end
    private_constant :LevelledLog

    # +contract_dir+ is where the contract is written, merged with what other tests recorded there.
    def initialize(consumer:, provider:, specification:, contract_dir:, log_level: nil)
      @parties = { consumer: { name: consumer }, provider: { name: provider } }
      @specification = specification
      @contract = File.absolute_path("#{consumer}-#{provider}.janus.json", contract_dir.to_s)
      @log = LevelledLog.new(log_level)
    end

    # Serves +interactions+ from one mock of +transport+'s, at +options+' +host+ and +port+, while the block
    # runs, which is given the mock's port. Answers an {Outcome}, the contract written if the test passed.
    def run(interactions, transport, options)
      test(interactions, { transport:, options: }) { |port, _| yield port }
    end

    # Hands the block the message +interaction+ describes, a {ReceivedMessage}. Answers as {#run} does.
    def hand(interaction)
      test([interaction]) { |_, (added)| yield ReceivedMessage.new(added.served.parts["message"] || {}) }
    end

    private

    def test(interactions, mock = nil)
      @engine = Engine.start(nil, @log)
      @session = call(Op::CONSUMER_SESSION_CREATE, P::Create.new(config: { **@parties, **bridge })).session
      # A plugin's own mock is started with what it serves, once that is armed (ADR 0117).
      hosted = mock && mock[:transport] != "http"
      port = start(mock) if mock && !hosted
      added = interactions.map { |interaction| add(interaction) }
      port = start(mock) if hosted
      answer, raised = Blocks.outcome { yield port, added }
      problems = added.flat_map { |each| report(each, raised) }
      finalise(expected: raised.nil? && problems.empty?)
      Outcome.new(answer:, raised:, problems:)
    ensure
      @engine&.close
    end

    def start(mock)
      started = call(Op::CONSUMER_SESSION_START_TRANSPORT, P::StartTransport.new(session: @session, **mock))
      URI(started.endpoint.fetch("base-url")).port
    end

    # What a session loads the plugins an interaction uses with, when +JANUS_PLUGIN_BRIDGE+ names it.
    def bridge
      program = ENV.fetch("JANUS_PLUGIN_BRIDGE", "")
      program.empty? ? {} : { "plugin-bridge": Declarations.plugin_bridge(program) }
    end

    def call(op, body, context = nil) = @engine.call(op, body, context)

    def add(interaction)
      description = interaction.description
      pact = P::PactSteps.new(specification: @specification, steps: interaction.steps)
      added = call(Op::CONSUMER_SESSION_ADD_PACT_INTERACTION,
                   P::AddPactInteraction.new(session: @session, pact:), "'#{description}'")
      (added.findings || []).each do |finding|
        @log.warn("'#{description}' #{finding.path}: #{finding.message}") if finding.kind == "lossy"
      end
      # A converted interaction's one variant is its example.
      about = { session: @session, handle: added.handle }
      variant = call(Op::CONSUMER_SESSION_VARIANTS, P::Variants.new(**about)).variants.first.id
      served = call(Op::CONSUMER_SESSION_SERVE_VARIANT, P::ServeVariant.new(**about, variant:))
      Added.new(description:, handle: added.handle, variant:, served:)
    end

    # Reports the test's verdict for one interaction, and answers what the mock found wanting in it.
    def report(added, raised)
      verdict = raised ? { status: "failed", reason: Report.raised(raised) } : { status: "passed" }
      result = call(Op::CONSUMER_SESSION_REPORT_VARIANT,
                    P::ReportVariant.new(session: @session, handle: added.handle, variant: added.variant,
                                         **verdict)).result
      if result.status == "not-exercised" || result.exercised == false
        return ["'#{added.description}': expected, and no request arrived that it matches best"]
      end

      Report.mismatches(result.mismatches).map { |mismatch| "'#{added.description}': #{mismatch}" }
    end

    def finalise(expected:)
      ended = call(Op::CONSUMER_SESSION_FINALISE,
                   P::Finalise.new(session: @session, write: { path: @contract, mode: "merge" }))
      return if ended.written || !expected

      raise ContractWithheldError.new(ended.results, ended.refused || [], {})
    end
  end
end
