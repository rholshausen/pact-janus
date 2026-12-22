# frozen_string_literal: true

require "fileutils"
require "json"
require "open3"
require "rbconfig"
require "tmpdir"

# The pact gem's API over the SDK (facade/, ADR 0142). Its specs, most of them the pact gem's own, run in a
# process of their own, since `require "pact/rspec"` configures the RSpec it is loaded in.
RSpec.describe "the pact gem's facade", :engine do
  facade = File.expand_path("../facade", __dir__)
  libraries = ["-I", File.expand_path("../lib", __dir__), "-I", File.join(facade, "lib")]

  it "passes its specs, which are the pact gem's own and what it does otherwise" do
    Dir.mktmpdir("janus-facade-") do |dir|
      # Where the pact gem's own specs find this, from its root.
      proto = "spec/internal/deps/services/pet_store/grpc/pet_store.proto"
      FileUtils.mkdir_p(File.join(dir, File.dirname(proto)))
      FileUtils.cp(File.join(facade, proto), File.join(dir, proto))
      # One seed for both, so that a failure is found again by running this again.
      seed = RSpec.configuration.seed.to_s
      output, status = Open3.capture2e(RbConfig.ruby, *libraries, "-S", "rspec", "--seed", seed,
                                       "--options", File.join(facade, ".rspec"), "--default-path",
                                       File.join(facade, "spec"), "-I", File.join(facade, "spec"), chdir: dir)
      expect(status).to be_success, output
      contracts = Dir[File.join(dir, "pacts/*.json")].to_h do |path|
        [File.basename(path), JSON.parse(File.read(path, encoding: "UTF-8"))["interactions"].size]
      end
      expect(contracts).to include(
        "Zoo App-Animal Service.janus.json" => 3,
        "pact-ruby-test-app-http-consumer-pact-ruby-test-app-provider.janus.json" => 2,
        "pact-ruby-test-app-async-message-consumer-pact-ruby-test-app-async-message-provider.janus.json" => 1,
        "pact-ruby-test-app-kakfa-consumer-pact-ruby-test-app-kafka-provider.janus.json" => 1
      )
    end
  end

  it "refuses a bundle that has the pact gem too" do
    Dir.mktmpdir("janus-facade-") do |dir|
      script = 'Gem.loaded_specs["pact"] = Gem::Specification.new("pact", "2.1.2"); require "pact"'
      output, status = Open3.capture2e(RbConfig.ruby, *libraries, "-e", script, chdir: dir)
      expect(status).not_to be_success
      expect(output).to include("pact_janus_facade replaces the pact gem, and this bundle has both")
    end
  end
end
