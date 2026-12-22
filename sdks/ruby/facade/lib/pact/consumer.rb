# frozen_string_literal: true

require "json"
require "uri"
require_relative "../pact_janus/pact_session"
require_relative "consumer/interaction_contents"
require_relative "consumer/mock_server"
require_relative "consumer/pact_config"
require_relative "consumer/references"
require_relative "consumer/http_interaction_builder"
require_relative "consumer/message_interaction_builder"

module Pact
  module Consumer
  end
end
