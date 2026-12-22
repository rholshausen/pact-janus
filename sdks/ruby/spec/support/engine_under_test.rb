# frozen_string_literal: true

require_relative "spec_documents"

# The engine the specs that need one run: what JANUS_ENGINE names; the release the SDK pins, when
# JANUS_ENGINE_RELEASE is set; and otherwise this tree's, built here.
module EngineUnderTest
  module_function

  def choose
    named = ENV.fetch("JANUS_ENGINE", "")
    return ENV["JANUS_ENGINE"] = File.absolute_path(named) unless named.empty?
    return unless ENV.fetch("JANUS_ENGINE_RELEASE", "").empty?

    build = %w[cargo build --package pact_janus_cli --bin janus-engine]
    system(*build, chdir: SpecDocuments::ROOT.to_s, exception: true)
    ENV["JANUS_ENGINE"] =
      SpecDocuments::ROOT.join("target/debug/janus-engine#{".exe" if Gem.win_platform?}").to_s
  end
end
