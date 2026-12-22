# frozen_string_literal: true

require "timeout"

module PactJanus
  # What is not a test's failure, though one of its blocks may raise it: the process ending, and a Timeout
  # around the test. An assertion is any other Exception, since RSpec's and Minitest's are not StandardErrors.
  PASSED_ON = [NoMemoryError, SignalException, SystemExit,
               (Timeout::ExitException if defined?(Timeout::ExitException))].compact.freeze
  private_constant :PASSED_ON

  # What every error of this SDK's own is. A mistake in how a test calls it is Ruby's ArgumentError or
  # TypeError, raised at the call.
  class Error < StandardError
  end

  # No engine could be started or fetched. Its message says how to get one.
  class EngineNotStartedError < Error
  end

  # The engine stopped answering, or answered what this SDK cannot read.
  class EmbeddingError < Error
  end

  # An error the engine answered with, in its own words (engine-protocol spec §10).
  class EngineError < Error
    # What went wrong, as a name that does not change: <tt>"interaction-invalid"</tt>.
    attr_reader :code
    attr_reader :category
    # What the engine says beside the message: a Hash, whose members depend on the code.
    attr_reader :details
    # Its causes, outermost first, each a {Generated::Protocol::ErrorLayer} (ADR 0054).
    attr_reader :chain

    # @api private
    def initialize(error, context = nil)
      @code = error.code
      @category = error.category || Generated::Protocol::Vocabulary::EngineErrorCategory::INTERNAL
      @details = error.details || {}
      @chain = error.chain || []
      lines = problems.map { |problem| "  #{problem["pointer"] || "(document)"}: #{problem["message"]}" }
      super(["#{"#{context}: " if context}#{error.message} [#{code}]", *lines].join("\n"))
    end

    # Every problem the engine found in a document it refused, each a Hash with a +pointer+ and a +message+.
    def problems = details["problems"].is_a?(Array) ? details["problems"] : []
  end

  # A variant the engine did not verify: the variant, the engine's result for it, and what the block raised,
  # or +nil+ when it raised nothing.
  VariantFailure = Data.define(:variant, :result, :cause)

  # {Janus#execute} ran every variant, and the engine did not verify at least one.
  class VariantsFailedError < Error
    # The interaction's description.
    attr_reader :interaction
    # Each variant that failed, a {VariantFailure}.
    attr_reader :failures

    # @api private
    def initialize(interaction, failures, selected)
      @interaction = interaction
      @failures = failures
      lines = failures.flat_map do |failure|
        ["  ✗ #{failure.variant}",
         *Report.indented(6, reason(failure), *Report.mismatches(failure.result.mismatches))]
      end
      super(["#{failures.size} of #{selected} variants failed for '#{interaction}':", *lines].join("\n"))
    end

    private

    def reason(failure)
      return Report.raised(failure.cause) if failure.cause
      return "nothing exercised the mock under this variant" if failure.result.status == "not-exercised"

      "the engine found this variant #{failure.result.status}"
    end
  end

  # {Janus#finalise} wrote no contract, because the engine withheld it: an interaction was not verified on a
  # variant it needs, or the engine refused one the suite added (ADR 0064).
  class ContractWithheldError < Error
    # The descriptions of the interactions that were not verified, then of those the engine refused.
    attr_reader :interactions
    # The engine's result for every interaction.
    attr_reader :results
    # The interactions the engine refused.
    attr_reader :refused

    # @api private
    def initialize(results, refused, descriptions)
      @results = results
      @refused = refused
      failed = results.reject { |result| result.status == "verified" }
      names = failed.map { |result| descriptions.fetch(result.handle, result.handle) }
      refusals = refused.map { |refusal| refusal.description || "an interaction" }
      @interactions = names + refusals
      lines = failed.zip(names).flat_map { |result, name| ["  #{name}: #{result.status}", *variants(result)] }
      lines += refused.zip(refusals).map do |refusal, name|
        "  #{name}: refused, #{refusal.message} [#{refusal.code}]"
      end
      super(["No contract written:", *lines].join("\n"))
    end

    private

    def variants(result)
      (result.variants || []).reject { |variant| variant.status == "verified" }.flat_map do |variant|
        reason = variant.test&.reason
        said = [("its test failed: #{reason}" if reason), *Report.mismatches(variant.mismatches)].compact
        ["    ✗ #{variant.variant}: #{variant.status}", *Report.indented(8, *said)]
      end
    end
  end

  # A state handler raises this, with its reason, to say this provider cannot be in the state it was asked
  # for, rather than that it failed to set it up.
  class StateUnsupportedError < Error
  end

  # {Verifier#verify}: the provider failed its verification.
  class VerificationFailedError < Error
    # The run's {VerificationResult}.
    attr_reader :result
    # Each result that failed it, a Hash as in the result's +results+. One that is pending fails nothing.
    attr_reader :failures

    # @api private
    def initialize(result)
      @result = result
      @failures = result.results.select { |each| each["status"] == "failed" && !each["pending"] }
      lines = failures.flat_map do |failure|
        about = failure["interaction"] || {}
        ["  ✗ #{about["description"]} [#{failure["variant"]}]",
         *Report.indented(6, *stopped(failure), *Report.mismatches(failure["mismatches"]))]
      end
      super(["The provider's verification failed#{":" if lines.any?}", *lines].join("\n"))
    end

    private

    # Why the variant was never compared, a handler's failure say, naming the hook.
    def stopped(failure)
      error = failure["error"] or return []

      [[failure["hook"], "#{error["message"]} [#{error["code"]}]"].compact.join(": ")]
    end
  end

  # How a failure is written, for the engine to record and a person to read.
  # @api private
  module Report
    module_function

    # What a block raised, as text a frame can carry: a message about a body may hold bytes that are not
    # text, and must not hide the failure it is about.
    def raised(error) = text("#{error.class}: #{error.message}")

    def text(text)
      text = text.dup.force_encoding(Encoding::UTF_8) if text.encoding == Encoding::BINARY
      text.encode(Encoding::UTF_8, invalid: :replace, undef: :replace).scrub
    end

    def mismatches(found)
      (found || []).map { |mismatch| [mismatch["path"], mismatch["message"] || mismatch].compact.join(" ") }
    end

    def indented(width, *texts)
      texts.flat_map { |text| text.split("\n").map { |line| (" " * width) + line } }
    end
  end
  private_constant :Report
end
