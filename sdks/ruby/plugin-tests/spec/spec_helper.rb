# frozen_string_literal: true

require "fileutils"
require "tmpdir"
require_relative "../../facade/spec/spec_helper"
require_relative "internal/pkg/client/pet_store/grpc/pet_store_services_pb"
require_relative "internal/app/consumers/pet_proto_consumer"

# What these tests need: the bridge, and the pinned plugins (plugin-bridge/pact-plugins.json).
module Plugins
  FACADE = File.expand_path("../../facade", __dir__)

  module_function

  def missing = %w[JANUS_PLUGIN_BRIDGE PACT_PLUGIN_DIR].select { |name| ENV.fetch(name, "").empty? }
  def required? = !ENV.fetch("JANUS_PLUGINS_REQUIRED", "").empty?
end

RSpec.configure do |config|
  config.exclusion_filter.delete(:plugins)
  # The last to run is what reads the contracts the others wrote.
  config.register_ordering(:global) do |groups|
    groups.shuffle(random: Random.new(config.seed)).partition { |group| !group.metadata[:contracts] }.flatten
  end
  config.before(:suite) do
    if Plugins.missing.any? && Plugins.required?
      raise "JANUS_PLUGINS_REQUIRED is set, and #{Plugins.missing.join(" and ")} is not"
    end

    # The pact gem's tests are run from its root, and name the proto file from there.
    dir = Dir.mktmpdir("janus-plugin-tests-")
    FileUtils.mkdir_p(File.join(dir, "spec/internal"))
    FileUtils.cp_r(File.join(Plugins::FACADE, "spec/internal/deps"), File.join(dir, "spec/internal"))
    Dir.chdir(dir)
  end
  config.after(:suite) do
    dir = Dir.pwd
    Dir.chdir(__dir__)
    FileUtils.rm_rf(dir) if File.basename(dir).start_with?("janus-plugin-tests-")
  end
  config.before { skip "#{Plugins.missing.join(" and ")} is not set" if Plugins.missing.any? }
end
