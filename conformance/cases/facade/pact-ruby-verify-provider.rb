# frozen_string_literal: true

# The pact gem's provider tests of an HTTP provider, which is a Rack application the facade serves: its pacts
# from a directory or a file, its states and the hooks around them, and what fails the test.

require "fileutils"
require "json"
require "logger"
require "open3"
require "rbconfig"
require "webmock"
require "pact/rspec"

# A suite's own rule, which would refuse a connection the facade makes.
WebMock.disable_net_connect!

def interaction(description, states: [], path: "/orders/42", request: {}, body: { id: 42 })
  { type: "Synchronous/HTTP", description:, providerStates: states, request: { method: "GET", path:, **request },
    response: { status: 200, headers: { "Content-Type" => ["application/json"] },
                body: { content: body, contentType: "application/json", encoded: false } } }
end

def pact(provider, *interactions, directory: "pacts/#{provider}")
  FileUtils.mkdir_p(directory)
  File.write("#{directory}/web-#{provider}.json",
             JSON.generate(consumer: { name: "web" }, provider: { name: provider }, interactions:,
                           metadata: { pactSpecification: { version: "4.0" } }))
  directory
end

# What the provider was asked, and what the suite did, in order.
HAPPENED = [] # rubocop:disable Style/MutableConstant
ORDERS = lambda do |env|
  HAPPENED << "#{env["REQUEST_METHOD"]} #{env["PATH_INFO"]}"
  id = env["PATH_INFO"][/\d+/].to_i
  [200, { "content-type" => "application/json" }, [JSON.generate(id:)]]
end

RSpec.configure { |config| config.before(:context) { HAPPENED.clear } }

Pact.configure do |config|
  config.before_provider_state_setup { HAPPENED << "all: setup" }
  config.after_provider_state_teardown { HAPPENED << "all: teardown" }
end

RSpec.describe "a provider", :pact, pact_entity: :provider do
  http_pact_provider "orders-api", opts: {
    app: ORDERS, http_port: 0, log_level: :error, logger: Logger.new($stderr),
    pact_dir: pact("orders-api", interaction("get an order", states: [{ name: "an order", params: { id: 42 } }]),
                   interaction("get an order nobody made", states: [{ name: "an order nobody declared" }]),
                   interaction("get an order without hooks", states: [{ name: "a quiet order" }]),
                   interaction("find an order", path: "/orders/1", body: { id: 7 },
                                                states: [{ name: "an order", params: { id: 7 } }],
                                                request: { generators: { path: {
                                                  type: "ProviderState", expression: "/orders/${id}"
                                                } } }))
  }

  before_state_setup { |name, params| HAPPENED << "before #{name} #{params["id"]}" }
  after_state_teardown { |name, params| HAPPENED << "after #{name} #{params["id"]}" }
  provider_state("an order") do
    set_up { |params| HAPPENED << "made #{params["id"]}" }
    tear_down { |params| HAPPENED << "removed #{params["id"]}" }
  end
  provider_state("a quiet order", opts: { skip_hooks: true }) { set_up { HAPPENED << "made quietly" } }

  after(:context) do
    around = lambda do |id|
      ["all: setup", "before an order #{id}", "made #{id}", "GET /orders/#{id}", "removed #{id}",
       "after an order #{id}", "all: teardown"]
    end
    expect(HAPPENED).to eq([*around.call(42), "all: setup", "GET /orders/42", "all: teardown", "all: setup",
                            "made quietly", "GET /orders/42", "all: teardown", *around.call(7)])
  end
end

RSpec.describe "a provider's pact by its path", :pact, pact_entity: :provider do
  directory = pact("anothers-api", interaction("get an order", body: { id: 42 }))
  http_pact_provider "by-path", opts: { app: ORDERS, pact_uri: "#{directory}/web-anothers-api.json" }
end

RSpec.describe "a provider that fails", :pact, pact_entity: :provider do
  http_pact_provider "failing-api", opts: {
    app: ORDERS, pact_dir: pact("failing-api", interaction("get an order", body: { id: 43 }), interaction("get it"))
  }
end

RSpec.describe "a state that cannot be set up", :pact, pact_entity: :provider do
  http_pact_provider "unready-api", opts: {
    app: ORDERS, pact_dir: pact("unready-api", interaction("get an order", states: [{ name: "an order" }]))
  }
  provider_state("an order") { set_up { raise "the database is down" } }
end

RSpec.describe "a state that is not torn down", :pact, pact_entity: :provider do
  http_pact_provider "leaking-api", opts: {
    app: ORDERS, pact_dir: pact("leaking-api", interaction("get an order", states: [{ name: "an order" }]))
  }
  provider_state("an order") { tear_down { raise "the order is locked" } }
end

RSpec.describe "a directory with no pact of the provider's", :pact, pact_entity: :provider do
  http_pact_provider "unknown-api", opts: { app: ORDERS, pact_dir: pact("others-api", interaction("get it")) }
end

RSpec.describe "a directory with no pact, which is allowed", :pact, pact_entity: :provider do
  http_pact_provider "untested-api", opts: { app: ORDERS, pact_dir: "nowhere", fail_if_no_pacts_found: false }
end

RSpec.describe "WebMock", :pact do
  it "is as the suite had it after the provider tests" do
    expect(WebMock::Config.instance.allow_net_connect).to be_falsy
  end
end

RSpec.describe "pact:verify", :pact do
  it "runs the provider tests" do
    pact("raked-api", interaction("get an order"))
    FileUtils.mkdir_p("spec/pact/consumers")
    File.write("Rakefile", 'load "pact/tasks/pact.rake"')
    File.write("spec/rails_helper.rb", "")
    File.write("spec/pact/consumers/web_spec.rb", <<~'RUBY')
      require "pact/rspec"
      RSpec.describe "a provider", :pact do
        orders = ->(_) { [200, { "content-type" => "application/json" }, ['{"id":42}']] }
        http_pact_provider "raked-api", opts: { app: orders, pact_dir: "pacts/raked-api" }
      end
    RUBY
    libraries = { "RUBYLIB" => $LOAD_PATH.join(File::PATH_SEPARATOR) }
    output, status = Open3.capture2e(libraries, RbConfig.ruby, "-S", "rake", "pact:verify")
    expect(status).to be_success, output
    expect(output).to include("ok      get an order", "1 example, 0 failures")
  end
end
