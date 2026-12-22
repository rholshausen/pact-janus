# frozen_string_literal: true

module Pact
  # Gives a Rails application the +pact:verify+ task.
  class Railtie < Rails::Railtie
    rake_tasks { load File.expand_path("tasks/pact.rake", __dir__) }
  end
end
