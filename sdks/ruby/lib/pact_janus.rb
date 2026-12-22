# frozen_string_literal: true

require_relative "pact_janus/version"
require_relative "pact_janus/generated"
require_relative "pact_janus/errors"
require_relative "pact_janus/blocks"
require_relative "pact_janus/shapes"
require_relative "pact_janus/interaction"
require_relative "pact_janus/message"
require_relative "pact_janus/engine"
require_relative "pact_janus/declarations"
require_relative "pact_janus/janus"
require_relative "pact_janus/loopback"
require_relative "pact_janus/verifier"
require_relative "pact_janus/recorder"

# The Pact Janus SDK for Ruby (staged plan S6.1b, ADR 0139): consumer and provider tests against the Janus
# engine.
# A consumer's test starts at {PactJanus::Janus}, and describes values with {PactJanus::Shapes}. A provider's
# starts at {PactJanus::Verifier}, or at {PactJanus::ShapeRecorder} to record what it answers. For RSpec or
# Minitest, require +pact_janus/rspec+ or +pact_janus/minitest+ instead.
# STYLE.md says how each primitive of the behavioural specification is spelled.
module PactJanus
end
