# frozen_string_literal: true

# What Bundler.require loads for this gem, as it loads +pact+ for the pact gem: a Rails application's
# +pact:verify+ task is there without a +require+.
require "pact"
