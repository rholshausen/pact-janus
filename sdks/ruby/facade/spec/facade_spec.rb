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

  it "refuses what it does not have yet by name" do
    { grpc: "S6.1b6c", plugin_http: "S6.1b6c" }.each do |kind, item|
      expect { described_class.new(kind, consumer_name: "web", provider_name: "api") }
        .to raise_error(Pact::NotPortedError, /has_#{kind}_pact_between .*#{item}/)
    end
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

  it "refuses a plugin's calls by name" do
    %i[with_proto_class with_proto_contents with_plugin with_plugin_contents].each do |call|
      expect { described.public_send(call, "csv", "0.0.6") }
        .to raise_error(Pact::NotPortedError, /#{call} .*S6.1b6c/)
    end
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

RSpec.describe Pact::Generators do
  include described_class

  it "writes an example its format says, and the same one each time" do
    formats = ["yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "EEE, d MMM yy h:mm a", "'at' H"]
    examples = formats.map { |format| generate_datetime(format:).as_basic["value"] }
    expect(examples).to eq(["2000-01-31T13:45:30.000Z", "Mon, 31 Jan 00 1:45 PM", "at 13"])
    expect(generate_random_string(size: 40).as_basic).to eq(generate_random_string(size: 40).as_basic)
  end
end
