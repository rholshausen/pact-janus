# frozen_string_literal: true

require "json"

# What the pact gem's own tests recorded, compared with +janus upgrade+ of the pact the gem (2.1.2, FFI
# 0.5.8.1) wrote running the same test with the same plugins, which is under pacts/.
RSpec.describe "the contracts of the pact gem's plugin tests", :contracts do
  pacts = Dir[File.expand_path("pacts/*.json", __dir__)]
          .select { |path| JSON.parse(File.read(path, encoding: "UTF-8")).dig("metadata", "plugins") }

  # The pact as the facade records the test: with a description where the test gave none, and without the
  # +contentType+ the gem adds to the parameters of a message's states (ADR 0142).
  def adapted(path)
    pact = JSON.parse(File.read(path, encoding: "UTF-8"))
    undescribed = path.end_with?("-app-provider.json") ? "a call to Pets/PetById" : "a grpc message"
    pact["interactions"].each do |interaction|
      interaction["description"] = undescribed if interaction["description"].empty?
      interaction["providerStates"].each { |state| state["params"]&.delete("contentType") }
    end
    pact
  end

  # The SDK has no call for an upgrade, so this sends the frame.
  def upgraded(pact)
    pipe = PactJanus.const_get(:Subprocess).start(nil, PactJanus.const_get(:Log).new(nil))
    engine = PactJanus.const_get(:Engine).new(pipe)
    bridge = PactJanus.const_get(:Declarations).plugin_bridge(ENV.fetch("JANUS_PLUGIN_BRIDGE"))
    answer = pipe.exchange(PactJanus::Generated::Protocol::RequestFrame.new(
                             type: "request", id: "upgrade", op: "upgrade/pact",
                             body: { pact:, options: { "plugin-bridge": bridge } }
                           ))
    JSON.parse(answer.ok.fetch("contract-text"))
  ensure
    engine&.close
  end

  # Each interaction that uses a plugin. What only the library that wrote a pact decides, and no plugin reads,
  # is left out of a pact a plugin's transport is driven by.
  def interactions(contract)
    contract["interactions"].select { |interaction| interaction["plugins"] }.to_h do |interaction|
      interaction.dig("selection", "variants").each do |variant|
        request = variant.dig("parts", "request")
        next unless request.is_a?(Hash) && request.dig("pact", "content").is_a?(Hash)

        request.delete("key")
        request["pact"]["content"]["metadata"].keep_if { |name, _| name == "plugins" }
        request["pact"]["content"]["interactions"][0].delete_if do |name, _|
          %w[key comments interactionMarkup].include?(name)
        end
      end
      [interaction["description"], interaction]
    end
  end

  it "has a pact to compare for each kind of test" do
    expect(pacts.size).to eq(6)
  end

  pacts.each do |path|
    it "records #{File.basename(path, ".json")} as janus upgrade does" do
      recorded = JSON.parse(File.read("pacts/#{File.basename(path, ".json")}.janus.json", encoding: "UTF-8"))
      expected = upgraded(adapted(path))
      expect(interactions(recorded)).to eq(interactions(expected)).and have_attributes(size: 1)
      expect(recorded["plugin-configurations"]).to eq(expected["plugin-configurations"])
    end
  end

  # The gem never asked the plugin about this one, and recorded the text of what the test wrote.
  it "records an asynchronous message as its plugin sets it up" do
    contract = JSON.parse(File.read(Dir["pacts/*-plugin-async-provider.janus.json"].first, encoding: "UTF-8"))
    request = contract.dig("interactions", 0, "selection", "variants", 0, "parts", "request")
    expect(request.dig("pact", "content", "interactions", 0, "contents"))
      .to include("contentType" => "application/matt", "content" => ["MATTtcpworldMATT"].pack("m0"))
  end
end
