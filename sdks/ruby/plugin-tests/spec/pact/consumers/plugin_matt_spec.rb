# frozen_string_literal: true

require 'pact/rspec'

RSpec.describe 'PactConsumers::MattPlugin', :pact do
  # The pact gem names 'pact-ruby-test-app-plugin-sync-provider' here, whose pact has no interaction of this
  # description, so its verifier had nothing to verify. This is the provider whose pact has it.
  mixed_pact_provider 'pact-ruby-test-app-plugin-http-provider', opts: {
    provider_setup_port: 9009,
    http: {
      http_port: 3000,
      log_level: :info,
      pact_dir: File.expand_path('../../pacts', __dir__)
    },
    async: {
      pact_dir: File.expand_path('../../pacts', __dir__)
    }
  }

  around do |example|
    previous_description_filter = ENV['PACT_DESCRIPTION']
    ENV['PACT_DESCRIPTION'] = 'an HTTP request to /matt'
    example.run
  ensure
    ENV['PACT_DESCRIPTION'] = previous_description_filter
  end

  handle_message 'a MATT message' do |_provider_state|
    body = 'MATTtcpworldMATT'
    metadata = { content_type: 'application/matt' }
    [body, metadata]
  end
end