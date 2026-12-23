# frozen_string_literal: true

require "rubygems"

# A release builds each gem with `gem build --strict` (.github/workflows/release-sdk.yml), which refuses one
# RubyGems has a warning about. Seen here, that is found by the change that causes it, and not by the release.
RSpec.describe Gem::Specification do
  root = File.expand_path("..", __dir__)

  %w[pact_janus pact_janus_facade].each do |name|
    it "has no warning about #{name}" do
      Dir.chdir(root) do
        specification = described_class.load(File.join(root, "#{name}.gemspec"))
        expect { specification.validate(false, true) }.not_to raise_error
      end
    end
  end
end
