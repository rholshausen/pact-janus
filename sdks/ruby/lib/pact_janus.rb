# frozen_string_literal: true

require_relative "pact_janus/version"
require_relative "pact_janus/generated"
require_relative "pact_janus/errors"
require_relative "pact_janus/shapes"
require_relative "pact_janus/interaction"
require_relative "pact_janus/message"
require_relative "pact_janus/engine"
require_relative "pact_janus/janus"

# The Pact Janus SDK for Ruby (staged plan S6.1b, ADR 0139): consumer tests against the Janus engine.
# {PactJanus::Janus} is where a test starts, and {PactJanus::Shapes} is what it describes values with.
# STYLE.md says how each primitive of the behavioural specification is spelled.
module PactJanus
end
