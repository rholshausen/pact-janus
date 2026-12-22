# frozen_string_literal: true

require "net/http"
require "tmpdir"

# What the facade does that the pact gem's own specs say nothing of.
RSpec.describe Pact::Consumer::PactConfig do
  def config(**) = described_class.new(:http, consumer_name: "web", provider_name: "api", opts: { ** })

  it "has the specification a suite names, as the engine has them" do
    asked = [nil, "V4", "v3", "3.0.0", 2, "1.1", "1"]
    expect(asked.map { |version| config(pact_specification: version).pact_specification })
      .to eq(%w[V4 V4 V3 V3 V2 V2 V2])
    expect { config(pact_specification: "5") }.to raise_error(ArgumentError, /Invalid pact specification/)
  end

  it "writes beside a Rails application, and in pacts otherwise" do
    expect(config.pact_dir).to eq("pacts")
    stub_const("Rails", Class.new { def self.root = Pathname("/app/web") })
    expect(config.pact_dir).to eq("/app/pacts")
    expect(config(pact_dir: "/elsewhere").pact_dir).to eq("/elsewhere")
  end

  it "has a mock's address as the pact gem does, and no other kind of suite" do
    kinds = %i[http grpc plugin_http plugin_sync_message plugin_async_message]
    configs = kinds.map { |kind| described_class.new(kind, consumer_name: "web", provider_name: "api") }
    expect(configs.map(&:mock_port)).to eq([0, 3009, 0, 0, 0])
    expect(configs.map(&:mock_host).uniq).to eq(["127.0.0.1"])
    expect { described_class.new(:pigeon, consumer_name: "web", provider_name: "api") }
      .to raise_error(ArgumentError, "unknown transport_type: pigeon")
  end

  it "refuses a provider's test by name" do
    dsl = Class.new { extend PactProducerDsl::ClassMethods }
    expect { dsl.http_pact_provider("api", opts: {}) }
      .to raise_error(Pact::NotPortedError, /http_pact_provider .*S6.1b6d.*PactJanus::Verifier/)
  end
end

RSpec.describe "a test that fails", pact_entity: :consumer do
  has_http_pact_between "web", "failing-api", opts: { pact_dir: Dir.mktmpdir("janus-facade-"),
                                                      log_level: :error }

  def described(description, path)
    new_interaction(description).with_request(method: :get, path:).will_respond_with(status: 200)
  end

  it "leaves nothing for the next, and records nothing" do
    expect { described("uncalled", "/uncalled").execute { nil } }
      .to raise_error(Pact::Consumer::HttpInteractionBuilder::InteractionMismatchesError)
    described("called", "/called").execute { |mock| Net::HTTP.get(URI("#{mock.url}/called")) }
    contract = JSON.parse(File.read(File.join(pact_config.pact_dir, "web-failing-api.janus.json")))
    expect(contract["interactions"].map { |interaction| interaction["description"] }).to eq(["called"])
  end

  it "says every failure its block gathered" do
    failed = begin
      described("gathered", "/gathered").execute do |mock|
        aggregate_failures do
          expect(Net::HTTP.get_response(URI("#{mock.url}/gathered")).code).to eq("201")
          expect(1).to eq(2)
        end
      end
    rescue RSpec::Expectations::ExpectationNotMetError => e
      e
    end
    expect(failed.message).to include("Got 2 failures", '"201"', "expected: 2")
  end
end

RSpec.describe "a message", pact_entity: :consumer do
  has_message_pact_between "worker", "events", opts: { pact_dir: Dir.mktmpdir("janus-facade-"),
                                                       log_level: :error }

  def recorded
    contract = JSON.parse(File.read(File.join(pact_config.pact_dir, "worker-events.janus.json")))
    contract["interactions"].find { |each| each["description"] == RSpec.current_example.description }
  end

  def described = new_interaction(RSpec.current_example.description)

  it "keeps each state, and its parameters as given" do
    described.given("an order exists").given("a customer", id: 5, code: "5", address: { city: "Hobart" })
             .with_json_contents(id: 5).execute { nil }
    expect(recorded["states"]).to eq(
      [{ "name" => "an order exists" },
       { "name" => "a customer",
         "params" => { "id" => 5, "code" => "5", "address" => { "city" => "Hobart" } } }]
    )
  end

  it "hands over metadata that is not text, and a list" do
    described.with_metadata(attempt: match_any_integer(3)).with_header("trace", "1").with_header(:retry, true)
             .with_json_contents([1, { id: 2 }]).execute do |payload, metadata|
      expect(payload).to eq([1, { "id" => 2 }])
      expect(metadata).to eq("contentType" => "application/json", "attempt" => 3,
                             "headers" => { "trace" => "1", "retry" => true })
    end
  end

  it "answers what the block does, and records nothing of one that raises" do
    expect(described.with_json_contents(id: 1).execute { :done }).to eq(:done)
    raising = new_interaction("raising").with_json_contents(id: 1)
    expect { raising.execute { raise "boom" } }.to raise_error("boom")
    expect { raising.execute { nil } }.to raise_error(/one-time only/)
    expect(File.read(File.join(pact_config.pact_dir, "worker-events.janus.json"))).not_to include("raising")
  end

  it "asks for its contents and its description" do
    expect { described.execute { nil } }.to raise_error(/invalid request format/)
    nameless = new_interaction.with_json_contents(id: 1)
    expect { nameless.execute { nil } }.to raise_error(/description is required/)
  end

  it "names the plugin a test needs when there is no bridge to load it" do
    named = ENV.delete("JANUS_PLUGIN_BRIDGE")
    message = described.with_plugin("matt", "0.1.1").with_plugin_contents("application/matt", response: {})
    expect { message.execute { nil } }.to raise_error(PactJanus::EngineError, /matt.*JANUS_PLUGIN_BRIDGE/m)
  ensure
    ENV["JANUS_PLUGIN_BRIDGE"] = named
  end

  it "asks for a plugin's contents" do
    expect { described.with_proto_contents(id: 1).execute { nil } }.to raise_error(/#with_proto_class/)
    expect { described.with_proto_class("nosuch.proto", "Pet") }.to raise_error(/nosuch.proto does not exist/)
    expect { described.with_proto_contents(id: generate_uuid) }
      .to raise_error("Pact::Generators::UuidGenerator cannot be used in a plugin's contents")
  end

  it "has the headers of an outbox item" do
    expect { outbox_headers }.to raise_error("Please require sbmt/outbox to use helper")
    names = %w[OUTBOX IDEMPOTENCY SEQUENCE EVENT_TIME DISPATCH_TIME]
    item = Class.new { names.each { |name| const_set("#{name}_HEADER_NAME", name.downcase) } }
    stub_const("Sbmt::Outbox::OutboxItem", item)
    described.with_headers(outbox_headers).with_json_contents(id: 1).execute do |_, metadata|
      expect(metadata["headers"]).to include("outbox" => "order_outbox_item", "sequence" => "68")
      expect(metadata["headers"].keys).to match_array(names.map(&:downcase))
    end
  end
end

RSpec.describe "a message a plugin's mock serves" do
  let(:proto) { File.join(__dir__, "internal/deps/services/pet_store/grpc/pet_store.proto") }

  def refused(builder, message)
    expect { builder.execute { nil } }.to raise_error(builder.class::InteractionBuilderError, message)
  end

  it "asks for its plugin, its type, its transport and its contents" do
    sync = -> { Pact::Consumer::PluginSyncMessageInteractionBuilder.new(nil) }
    refused(sync.call, /invalid request format/)
    refused(sync.call.with_request(a: 1), /invalid response format/)
    refused(sync.call.with_request(a: 1).will_respond_with_meta(b: 1), /#with_content_type/)
    typed = -> { Pact::Consumer::PluginAsyncMessageInteractionBuilder.new(nil).with_contents(a: 1).with_content_type("a/b") }
    refused(typed.call, /#with_transport/)
    refused(typed.call.with_transport("matt"), /#with_plugin/)
    refused(Pact::Consumer::PluginAsyncMessageInteractionBuilder.new(nil), /invalid contents format/)
  end

  it "asks for a gRPC call's service and its method" do
    grpc = -> { Pact::Consumer::GrpcInteractionBuilder.new(nil) }
    refused(grpc.call, /#with_service/)
    refused(grpc.call.with_service(proto, "Pets/PetById"), /invalid request format/)
    wrong = { "" => "cannot be blank", "PetById" => "PetById, should be like service/SomeMethod" }
    wrong.each do |method, said|
      expect { grpc.call.with_service(proto, method) }.to raise_error("invalid grpc method: #{said}")
    end
    expect { grpc.call.with_service("nosuch.proto", "Pets/PetById") }
      .to raise_error("proto file nosuch.proto does not exist")
  end

  it "gives the plugin what the test says beside the contents" do
    grpc = Pact::Consumer::GrpcInteractionBuilder.new(nil).with_service(proto, "Pets/PetById", ["protos"])
                                                 .with_request(id: 1).will_respond_with_meta(status: "OK")
    expect(JSON.parse(grpc.interaction_json)).to include(
      "pact:protobuf-config" => { "additionalIncludes" => [File.expand_path("protos")] },
      "responseMetadata" => { "status" => "OK" }
    )
    async = Pact::Consumer::PluginAsyncMessageInteractionBuilder.new(nil).with_contents(a: 1)
    expect(JSON.parse(async.with_plugin_metadata("pact:proto" => "a.proto").interaction_json))
      .to eq("a" => 1, "pact:proto" => "a.proto")
  end
end

RSpec.describe Pact::Generators do
  include described_class

  it "writes an example its format says, and the same one each time" do
    formats = ["yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "EEE, d MMM yy h:mm a", "'at' H"]
    examples = formats.map { |format| generate_datetime(format:).as_basic["value"] }
    expect(examples).to eq(["2000-01-31T13:45:30.000Z", "Mon, 31 Jan 00 1:45 PM", "at 13"])
    expect(generate_random_string(size: 40).as_basic).to eq(generate_random_string(size: 40).as_basic)
  end
end
