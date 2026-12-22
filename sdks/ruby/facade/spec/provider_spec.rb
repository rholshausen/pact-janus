# frozen_string_literal: true

require "fileutils"
require "json"
require "tmpdir"

# What the facade's provider tests do that the pact gem's did not, or did otherwise. What they do alike is in
# the conformance suite's pact-ruby-verify-* cases.
RSpec.describe Pact::Provider::PactConfig do
  around { |example| Dir.mktmpdir("janus-provider-") { |dir| Dir.chdir(dir) { example.run } } }

  let(:happened) { [] }
  let(:app) do
    lambda do |env|
      happened << env["PATH_INFO"]
      [204, {}, []]
    end
  end

  def pact(*interactions)
    File.write("pact.json", JSON.generate(consumer: { name: "web" }, provider: { name: "api" }, interactions:,
                                          metadata: { pactSpecification: { version: "4.0" } }))
  end

  def get(description, *states)
    { type: "Synchronous/HTTP", description:, providerStates: states.map { |name| { name: } },
      request: { method: "GET", path: "/#{description.tr(" ", "-")}" }, response: { status: 204 } }
  end

  def message(content, type, metadata: {}, rules: {})
    { type: "Asynchronous/Messages", description: "a message", metadata:, matchingRules: rules,
      contents: { content:, contentType: type, encoded: false } }
  end

  def config(kind = :http, **) = described_class.new(kind, provider_name: "api", opts: { pact_dir: ".", ** })

  # Verifies, and answers the run's report.
  def verified(config)
    printed = StringIO.new
    stdout = $stdout
    $stdout = printed
    config.new_verifier.verify!
    printed.string
  ensure
    $stdout = stdout
  end

  def with_env(variables)
    was = ENV.to_h.slice(*variables.keys)
    ENV.update(variables)
    yield
  ensure
    variables.each_key { |name| ENV[name] = was[name] }
  end

  describe "states" do
    def state(config, name, *does)
      log = happened
      config.new_provider_state(name) do
        set_up { log << "#{name} up" } if does.include?(:up)
        tear_down { log << "#{name} down" } if does.include?(:down)
      end
    end

    it "are torn down in reverse, with the suite's hooks around each" do
      pact(get("one", "a", "b"))
      provider = config(app:)
      state(provider, "a", :up, :down)
      state(provider, "b", :down)
      provider.before_setup { |name, _| happened << "before #{name}" }
      provider.after_teardown { |name, _| happened << "after #{name}" }
      verified(provider)
      expect(happened).to eq(["before a", "a up", "before b", "/one", "b down", "after b", "a down",
                              "after a"])
    end

    it "are warned of when the suite has none of the name" do
      pact(get("one", "a"))
      expect(verified(config(app:))).to include("state-unhandled", "'a'", "ok      one")
    end
  end

  describe "a message" do
    def produce(interaction, &)
      pact(interaction)
      provider = config(:async)
      provider.new_message_handler("a message", &) if block_given?
      verified(provider)
    end

    it "that is text is of the type the pact expects, unless its handler names one" do
      expect(produce(message({ id: 5 }, "application/vnd.api+json")) do
        ['{"id":5}', {}]
      end).to include("VERIFIED")
      expect(produce(message("hello", "text/plain")) { ["hello", {}] }).to include("VERIFIED")
      expect { produce(message("hello", "text/plain")) { ["hello", { content_type: "text/html" }] } }
        .to raise_error(Pact::Provider::BaseVerifier::VerificationError, %r{text/plain})
    end

    it "may have no metadata, or metadata that is not text" do
      expect(produce(message({ id: 5 }, "application/json")) { [{ id: 5 }, nil] }).to include("VERIFIED")
      expect(produce(message({ id: 5 }, "application/json", metadata: { size: 3 })) do
        [{ id: 5 }, { size: 3 }]
      end)
        .to include("VERIFIED")
      any = { metadata: { key: { matchers: [{ match: "regex", regex: ".*" }] } } }
      expect(produce(message({ id: 5 }, "application/json", metadata: { key: "k" }, rules: any)) do
        [{ id: 5 }, { key: nil }]
      end).to include("VERIFIED")
    end

    it "fails by name when nothing handles it" do
      expect { produce(message({}, "application/json")) }
        .to raise_error(Pact::Provider::BaseVerifier::VerificationError, /a message.*no .*hook/m)
    end
  end

  describe "the environment" do
    it "names a list with commas, and selectors as JSON" do
      with_env("PACT_CONSUMER_VERSION_TAGS" => "prod, dev", "PACT_PROVIDER_VERSION_TAGS" => "main") do
        expect(config.consumer_version_selectors)
          .to eq([{ tag: "prod", latest: true }, { tag: "dev", latest: true }])
        expect(config.provider_version_tags).to eq(["main"])
      end
      with_env("PACT_CONSUMER_VERSION_SELECTORS" => '[{"mainBranch": true}]') do
        tagged = config(consumer_version_tags: ["prod"])
        expect(tagged.consumer_version_selectors).to eq([{ "mainBranch" => true }])
      end
      with_env("PACT_CONSUMER_VERSION_SELECTORS" => "main") do
        expect { config.consumer_version_selectors }
          .to raise_error(described_class::ProviderConfigurationError,
                          /PACT_CONSUMER_VERSION_SELECTORS is not JSON/)
      end
    end

    it "turns an option off, as it turns one on" do
      with_env("PACT_PUBLISH_VERIFICATION_RESULTS" => "false", "PACT_VERIFIER_ENABLE_PENDING" => "true") do
        expect(config(publish_verification_results: true).publish?).to be(false)
        expect(config(enable_pending: false).enable_pending?).to be(true)
      end
    end

    it "narrows the run, which fails when that leaves nothing" do
      pact(get("one", "a"), get("two"))
      { "PACT_DESCRIPTION" => "two", "PACT_PROVIDER_STATE" => "a", "PACT_PROVIDER_NO_STATE" => "true" }
        .each { |name, value| with_env(name => value) { verified(config(app:)) } }
      expect(happened).to eq(["/two", "/one", "/two"])
      with_env("PACT_DESCRIPTION" => "three") do
        expect { verified(config(app:)) }
          .to raise_error(Pact::Provider::BaseVerifier::VerifierError, /"api" was not verified.*matches none/)
      end
    end
  end

  it "says that results with no version are not published" do
    provider = config(app:, broker_url: "http://127.0.0.1:1", publish_verification_results: true)
    expect { expect { verified(provider) }.to raise_error(Pact::Provider::BaseVerifier::VerificationError) }
      .to output(/not published, since there is no provider_version/).to_stderr
  end

  it "names a file in the directory that is no pact" do
    File.write("notes.json", "[]")
    expect { verified(config(app:)) }
      .to raise_error(Pact::Provider::BaseVerifier::VerifierError, "./notes.json is not a pact")
  end

  it "asks for an application, and for Gruf, when there is none" do
    pact(get("one"))
    expect { verified(config) }
      .to raise_error(Pact::Provider::BaseVerifier::VerifierError, /no provider to verify: give opts an app:/)
    expect { verified(config(:grpc)) }.to raise_error(LoadError, /served by Gruf: add it to the Gemfile/)
  end

  it "takes where the pacts are from any kind of a provider of several" do
    opts = { log_level: :error, http: { app: }, async: { pact_dir: "there" } }
    provider = described_class.new(:mixed, provider_name: "api", opts:)
    expect([provider.pact_dir, provider.log_level, provider.grpc]).to eq(["there", :error, nil])
    expect { described_class.new(:mixed, provider_name: "api", opts: { pact_dir: "there" }) }
      .to raise_error(ArgumentError, /needs opts of http:, grpc: or async:/)
  end

  it "is declared once, at the top of a suite, before what is said of it" do
    dsl = Class.new do
      extend PactProducerDsl::ClassMethods

      def self.top_level? = true
      def self.before(*) = nil
      def self.it(*, **) = nil
    end
    expect { dsl.provider_state("a") { set_up { nil } } }.to raise_error(/should be declared first/)
    dsl.http_pact_provider("api")
    expect { dsl.http_pact_provider("api") }.to raise_error(/cannot be declared more than once/)
    expect { dsl.handle_message("a") { nil } }.to raise_error(/can only be used with message_pact_provider/)
  end
end
