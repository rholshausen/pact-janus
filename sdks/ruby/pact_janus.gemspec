# frozen_string_literal: true

require_relative "lib/pact_janus/version"

Gem::Specification.new do |gem|
  gem.name = "pact_janus"
  gem.version = PactJanus::VERSION
  gem.summary = "The Pact Janus SDK for Ruby"
  gem.description = "Consumer and provider tests against the Janus engine, run as janus-engine"
  gem.authors = ["Pact Janus contributors"]
  gem.homepage = "https://github.com/rholshausen/pact-janus"
  gem.license = "Apache-2.0"
  gem.required_ruby_version = ">= 3.2"
  # Never pushed to a registry until it graduates (ADR 0060): RubyGems refuses a push anywhere else.
  gem.metadata = { "allowed_push_host" => "https://rubygems.invalid", "rubygems_mfa_required" => "true",
                   "changelog_uri" => "#{gem.homepage}/blob/main/sdks/ruby/CHANGELOG.md",
                   "documentation_uri" => "https://rholshausen.github.io/pact-janus/" }
  # Bundler reads this in a checkout at the release's tag (ADR 0141), and `gem build` here.
  gem.files = Dir["lib/**/*.rb", "README.md", "STYLE.md", "CHANGELOG.md", base: __dir__]
end
