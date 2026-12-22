# frozen_string_literal: true

require "json"
require "net/http"
require "socket"

# What the facade does with a plugin that the pact gem's own tests say nothing of.
module FacadeSpec
  PROTO = "spec/internal/deps/services/pet_store/grpc/pet_store.proto"
  OPTS = { pact_dir: "facade", log_level: :error }.freeze

  def described = new_interaction(RSpec.current_example.description)

  def recorded
    Dir["facade/#{pact_config.consumer_name}-*.janus.json"]
      .flat_map { |path| JSON.parse(File.read(path))["interactions"] }
      .find { |each| each["description"] == RSpec.current_example.description }
  end

  # What the contract has of a part, by slot.
  def part(name)
    recorded.dig("selection", "variants", 0, "parts", name).transform_values { |slot| slot["content"] }
  end
end

RSpec.describe "an HTTP interaction with a plugin", pact_entity: :consumer do
  include FacadeSpec

  has_plugin_http_pact_between "http", "api", opts: FacadeSpec::OPTS

  let(:matt) { { "Content-Type" => "application/matt" } }
  let(:request) { { method: :post, path: "/matt", headers: matt, body: { request: { body: "hello" } } } }
  let(:response) { { status: 200, headers: matt, body: { response: { body: "world" } } } }

  def post(mock, target = "/matt", body = "MATThelloMATT", **headers)
    headers = { "content-type" => "application/matt" }.merge(headers.transform_keys(&:to_s))
    Net::HTTP.start(mock.host, mock.port) { |http| http.post(target, body, headers) }
  end

  it "records everything the test says, and serves it" do
    described.with_plugin("matt", "0.1.1")
             .with_request(**request, path: match_regex(%r{/m.*}, "/matt"), query: { "q" => "1" },
                                      headers: matt.merge("X-Trace" => match_any_string("a")))
             .will_respond_with(**response, status: 201, headers: matt.merge("X-Kind" => "new"))
             .execute do |mock|
      answer = post(mock, "/matter?q=1", "x-trace": "b")
      expect([answer.code, answer["x-kind"], answer.body]).to eq(%w[201 new MATTworldMATT])
    end
    expect(part("request")).to include("query" => { "q" => ["1"] },
                                       "headers" => include("x-trace" => ["a"]))
    expect(part("response")).to include("status" => 201, "headers" => include("x-kind" => ["new"]))
  end

  it "has a body no plugin claims, and one with no body" do
    described.with_request(method: "GET", path: "/order").with_plugin("matt", "0.1.1")
             .will_respond_with(status: 200, body: { id: match_any_integer(5) },
                                headers: { "content-type" => "application/json" }).execute do |mock|
      expect(JSON.parse(Net::HTTP.get(URI("#{mock.url}/order")))).to eq("id" => 5)
    end
    text = { "content-type" => "text/plain" }
    new_interaction("text").with_plugin("matt", "0.1.1").with_request(method: "GET", path: "/text")
                           .will_respond_with(status: 200, body: "hello", headers: text).execute do |mock|
      expect(Net::HTTP.get(URI("#{mock.url}/text"))).to eq("hello")
    end
  end

  it "says what the plugin found, and records nothing" do
    interaction = described.with_plugin("matt", "0.1.1").with_request(**request).will_respond_with(**response)
    expect { interaction.execute { |mock| post(mock, "/matt", "MATTotherMATT") } }
      .to raise_error(Pact::Consumer::PluginHttpInteractionBuilder::InteractionMismatchesError,
                      /expected body 'hello' is not equal to actual body 'other'/)
    expect(recorded).to be_nil
  end

  it "needs a plugin, and is served over http" do
    expect { described.with_request(**request).will_respond_with(**response).execute { nil } }
      .to raise_error(Pact::Consumer::PluginHttpInteractionBuilder::InteractionBuilderError, /#with_plugin/)
    expect { described.with_plugin("matt", "0.1.1").with_request(**request, headers: {}) }
      .to raise_error(/a body needs a content-type header/)
    expect { described.with_transport("matt") }.to raise_error(/served over http, and not 'matt'/)
    absent = new_interaction("absent").with_plugin("nosuch", "9.9.9").with_request(**request)
                                      .will_respond_with(**response)
    expect { absent.execute { nil } }.to raise_error(PactJanus::EngineError, /nosuch/)
  end
end

RSpec.describe "a synchronous message a plugin serves", pact_entity: :consumer do
  include FacadeSpec

  has_plugin_sync_message_pact_between "sync", "api", opts: FacadeSpec::OPTS

  def exchange(interaction)
    interaction.with_plugin("matt", "0.1.1").with_content_type("application/matt").with_transport("matt")
               .with_request(body: "hi").will_respond_with(body: "yo")
  end

  # The mock says it has started just before it listens.
  def ask(mock, text)
    attempts ||= 0
    TCPSocket.open(mock.host, mock.port) { |socket| socket.write("MATT#{text}MATT\n") && socket.gets }
  rescue Errno::ECONNREFUSED
    raise if (attempts += 1) > 50

    sleep 0.02
    retry
  end

  it "is served by the plugin's mock, whose answer the block has" do
    answer = exchange(described).given("a").given("b", id: 5, code: "5").execute do |handle, mock|
      expect(handle).to be_nil
      expect(mock).to have_attributes(transport: "matt", url: "matt://127.0.0.1:#{mock.port}")
      ask(mock, "hi")
    end
    expect(answer).to eq("MATTyoMATT\n")
    expect(recorded["states"]).to eq([{ "name" => "a" },
                                      { "name" => "b", "params" => { "id" => 5, "code" => "5" } }])
  end

  it "fails with what the plugin found, and with what the block raised" do
    expect { exchange(described).execute { |_, mock| ask(mock, "other") } }
      .to raise_error(Pact::Consumer::PluginSyncMessageInteractionBuilder::InteractionMismatchesError,
                      /Expected 'hi', but received 'other'/)
    raising = exchange(described)
    expect { raising.execute { |_, mock| ask(mock, "hi") && raise("boom") } }.to raise_error("boom")
    expect { raising.execute { nil } }.to raise_error(/one-time only/)
    expect(recorded).to be_nil
  end
end

RSpec.describe "a gRPC call", pact_entity: :consumer do
  include FacadeSpec

  has_grpc_pact_between "grpc", "api", opts: FacadeSpec::OPTS.merge(mock_port: 0)

  def by_id = described.with_service(FacadeSpec::PROTO, "Pets/PetById").with_request(id: match_any_integer(1))

  def ask(mock)
    address = "#{mock.host}:#{mock.port}"
    PetStore::Grpc::PetStore::V1::Pets::Stub.new(address, :this_channel_is_insecure).pet_by_id(
      PetStore::Grpc::PetStore::V1::PetByIdRequest.new(id: 7)
    )
  end

  it "answers the response's metadata" do
    refused = by_id.will_respond_with_meta("grpc-status" => "NOT_FOUND", "grpc-message" => "no such pet")
    refused.execute { |_, mock| expect { ask(mock) }.to raise_error(GRPC::NotFound, /no such pet/) }
  end

  it "finds a file's imports in the directories the test names" do
    imports = described.with_service(FacadeSpec::PROTO, "Pets/PetById", [File.dirname(FacadeSpec::PROTO)])
    pet = imports.with_request(id: 7).will_respond_with(pet: { id: 7, name: "Rex" })
                 .execute { |_, mock| ask(mock).pet }
    expect([pet.id, pet.name]).to eq([7, "Rex"])
  end

  it "fails when it is not made, and with what the plugin refuses" do
    expect { by_id.will_respond_with(pet: { id: 7 }).execute { nil } }
      .to raise_error(Pact::Consumer::GrpcInteractionBuilder::InteractionMismatchesError, /Did not receive/)
    expect { by_id.will_respond_with(pet: { nosuch: 7 }).execute { nil } }
      .to raise_error(PactJanus::EngineError, /has no field 'nosuch'/)
    expect(recorded).to be_nil
  end
end

RSpec.describe "a message a plugin sets up", pact_entity: :consumer do
  include FacadeSpec

  has_message_pact_between "worker", "events", opts: FacadeSpec::OPTS

  it "is handed over as its octets, with its metadata" do
    described.with_proto_class(FacadeSpec::PROTO, "Pet")
             .with_proto_contents(id: match_any_integer(1), name: "Rex")
             .with_header("trace", match_any_string("a")).execute do |payload, metadata|
      expect(payload.encoding).to eq(Encoding::BINARY)
      expect(PetStore::Grpc::PetStore::V1::Pet.decode(payload).name).to eq("Rex")
      expect(metadata).to eq("contentType" => "application/protobuf;message=.pet_store.v1.Pet",
                             "headers" => { "trace" => "a" })
    end
  end
end
