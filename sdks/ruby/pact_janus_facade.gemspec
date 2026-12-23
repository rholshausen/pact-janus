# frozen_string_literal: true

require_relative "lib/pact_janus/version"

# Beside pact_janus.gemspec, and not in facade/, so that the one glob finds both (ADR 0141, ADR 0142).
Gem::Specification.new do |gem|
  gem.name = "pact_janus_facade"
  gem.version = PactJanus::VERSION
  gem.summary = "The pact gem's API over the Pact Janus SDK for Ruby"
  gem.description = "Runs tests written with the pact gem (2.x) on the Janus engine, in that gem's place"
  gem.authors = ["Pact Janus contributors", "Pact Foundation contributors"]
  gem.homepage = "https://github.com/rholshausen/pact-janus"
  documents = "#{gem.homepage}/blob/main"
  # Its DSL is the pact gem's, which is published under the MIT licence.
  gem.licenses = %w[Apache-2.0 MIT]
  gem.required_ruby_version = ">= 3.2"
  # Never pushed to a registry until it graduates (ADR 0060): RubyGems refuses a push anywhere else.
  gem.metadata = { "allowed_push_host" => "https://rubygems.invalid", "rubygems_mfa_required" => "true",
                   "changelog_uri" => "#{documents}/sdks/ruby/CHANGELOG.md",
                   "documentation_uri" => "#{documents}/Documentation/consumer-test-migration.md" }
  gem.files = Dir["facade/lib/**/*.{rb,rake}", "facade/README.md", "facade/LICENSE-pact-ruby", base: __dir__]
  gem.require_paths = ["facade/lib"]
  gem.add_dependency "pact_janus", PactJanus::VERSION
  # What a provider's app is served by while it is verified. The pact gem brings them too.
  gem.add_dependency "rack", ">= 2.2", "< 4"
  gem.add_dependency "webrick", "~> 1.8"
end
