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
    { message: "S6.1b6b", grpc: "S6.1b6c", plugin_http: "S6.1b6c" }.each do |kind, item|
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

RSpec.describe Pact::Generators do
  include described_class

  it "writes an example its format says, and the same one each time" do
    formats = ["yyyy-MM-dd'T'HH:mm:ss.SSSXXX", "EEE, d MMM yy h:mm a", "'at' H"]
    examples = formats.map { |format| generate_datetime(format:).as_basic["value"] }
    expect(examples).to eq(["2000-01-31T13:45:30.000Z", "Mon, 31 Jan 00 1:45 PM", "at 13"])
    expect(generate_random_string(size: 40).as_basic).to eq(generate_random_string(size: 40).as_basic)
  end
end
