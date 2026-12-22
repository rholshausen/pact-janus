# frozen_string_literal: true

# Both gems answer to `require "pact"`, and whichever came first would run the suite.
if Gem.loaded_specs.key?("pact")
  raise LoadError, "pact_janus_facade replaces the pact gem, and this bundle has both. " \
                   "Take `gem \"pact\"` out of the Gemfile, or `gem \"pact_janus_facade\"`"
end

require "pact_janus"

# The pact gem's API (2.x) over the Janus engine (staged plan S6.1b6, ADR 0142): what a suite written with
# that gem calls, spelled as it spells it. `Documentation/consumer-test-migration.md` and
# `Documentation/provider-test-migration.md` say what each spelling does here.
#
# Ported from pact-ruby at bbce15b (pact 2.1.2), under its MIT licence (`LICENSE-pact-ruby`).
module Pact
  class Error < StandardError; end
end

require_relative "pact/configuration"
require_relative "pact/matchers"
require_relative "pact/generators"
require_relative "pact/consumer"
require_relative "pact/provider"
require_relative "pact/railtie" if defined?(Rails::Railtie)
