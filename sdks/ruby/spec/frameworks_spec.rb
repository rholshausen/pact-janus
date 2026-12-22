# frozen_string_literal: true

require "open3"
require "rbconfig"
require "tmpdir"

# What the user's test files below are written with.
module UsersTests
  # A run's output and whether it passed.
  Ran = Struct.new(:output, :passed)

  ORDER = <<~RUBY
    GET_ORDER = janus.interaction("get an order").request(method: "GET", path: "/orders/42")
                     .response(status: 200, body: { id: integer(42), note: optional(string("urgent")) })
  RUBY
  ANOTHER = <<~RUBY.chomp
    janus.interaction("another").request(method: "GET", path: "/orders/42")
         .response(status: 200, body: { id: integer(42) })
  RUBY
  FETCH = "order = JSON.parse(Net::HTTP.get(URI(\"\#{mock.url}/orders/42\")))"
end

# What the integrations do that a framework case does not show: each example writes a user's test file and
# runs it with its framework, in a directory and a process of its own.
RSpec.describe "the test-framework integrations", :engine do
  around do |example|
    Dir.mktmpdir { |dir| (@dir = dir) && example.run }
  end

  def run(name, text, *command)
    File.write(File.join(@dir, name), text)
    lib = File.expand_path("../lib", __dir__)
    output, status = Open3.capture2e({ "RUST_LOG" => nil }, RbConfig.ruby, "-I", lib, *command, name,
                                     chdir: @dir)
    UsersTests::Ran.new(output.force_encoding(Encoding::UTF_8), status.success?)
  end

  def rspec(body, describe: '"orders"')
    run("orders_spec.rb", <<~RUBY, "-S", "rspec")
      require "json"
      require "net/http"
      require "pact_janus/rspec"
      RSpec.describe #{describe} do
        extend PactJanus::Shapes
        janus = use_janus(consumer: "web-app", provider: "orders-api")
        #{UsersTests::ORDER.sub("GET_ORDER", "get_order")}
        #{body}
      end
    RUBY
  end

  def minitest(body, base: "Minitest::Test", before: "")
    run("orders_test.rb", <<~RUBY)
      require "json"
      require "minitest/autorun"
      require "net/http"
      require "pact_janus/minitest"
      #{before}
      class OrdersTest < #{base}
        extend PactJanus::Shapes
        use_janus consumer: "web-app", provider: "orders-api"
        #{UsersTests::ORDER}
        #{body}
      end
    RUBY
  end

  def contract = File.join(@dir, "contracts/web-app-orders-api.janus.json")

  describe "RSpec's aggregate_failures" do
    it "fails the variant and withholds the contract, naming every expectation that failed in it" do
      ran = rspec(<<~RUBY, describe: '"orders", :aggregate_failures')
        it "reads the note" do
          janus.execute(get_order) do |mock|
            #{UsersTests::FETCH}
            expect(order["id"]).to eq(7)
            expect(order["note"]).to eq("urgent")
          end
        end
      RUBY
      expect(ran.output).to include("2 of 2 variants failed", "expected: 7", 'expected: "urgent"',
                                    "No contract written")
      expect(ran.passed).to be(false)
      expect(File).not_to exist(contract)
    end

    it "fails a variant's own example, and leaves a passing suite alone" do
      ran = rspec(<<~RUBY, describe: '"orders", :aggregate_failures')
        each_variant(get_order) { |mock| #{UsersTests::FETCH}; expect(order["id"]).to eq(42) }
        it("holds failures outside a block as ever") { expect(1).to eq(1) }
      RUBY
      expect(ran.output).to include("3 examples, 0 failures")
      expect(File).to exist(contract)
    end

    it "fails a provider's handler" do
      ran = run("handler_spec.rb", <<~RUBY, "-S", "rspec")
        require "pact_janus/rspec"
        require #{File.expand_path("conformance/scripted_engine", __dir__).dump}
        RSpec.describe "a handler", :aggregate_failures do
          it "fails" do
            call = { "point" => "state-setup", "hook" => "state-1", "context" => {} }
            engine = Conformance::ScriptedEngine.new({ "invoke" => [call] })
            File.write("pact.json", "{}")
            verifier = PactJanus::Verifier.new(provider_url: "", pacts: "pact.json", engine: -> { engine })
            verifier.state("a") { expect(1).to eq(2) }
            verifier.verify
            puts "ANSWERED \#{engine.invocations.first["result"]["outcome"]}"
          end
        end
      RUBY
      expect(ran.output).to include("ANSWERED failed")
    end
  end

  it "skips an example a block skips, and withholds what it did not verify" do
    ran = rspec('it("skips") { janus.execute(get_order) { skip "not today" } }')
    expect(ran.output).to include("not today", "1 example, 0 failures, 1 pending", "No contract written")
    ran = minitest('def test_skips = janus.execute(GET_ORDER) { skip "not today" }')
    expect(ran.output).to include("0 failures, 0 errors, 1 skips", "OrdersTest: No contract written")
    expect(ran.passed).to be(false)
  end

  it "gives a variant's block the example's own helpers, and nests" do
    ran = rspec(<<~RUBY)
      let(:id) { 42 }
      before { @seen = true }
      context "nested" do
        each_variant(#{UsersTests::ANOTHER}) do |mock, variant|
          #{UsersTests::FETCH}
          expect([order["id"], @seen, variant.id]).to eq([id, true, "base"])
        end
      end
    RUBY
    expect(ran.output).to include("1 example, 0 failures")
  end

  it "fails a Minitest run no test of which failed, when the contract is withheld" do
    ran = minitest("def test_leaves_early = janus.execute(GET_ORDER) { break }")
    expect(ran.output).to include("0 failures, 0 errors", "OrdersTest: No contract written")
    expect(ran.passed).to be(false)
  end

  it "makes each variant a test under Minitest::Spec, and in a class with tests like it" do
    ran = run("orders_test.rb", <<~RUBY)
      require "json"
      require "minitest/autorun"
      require "net/http"
      require "pact_janus/minitest"
      describe "orders" do
        extend PactJanus::Shapes
        janus = use_janus(consumer: "web-app", provider: "orders-api")
        #{UsersTests::ORDER.sub("GET_ORDER", "get_order")}
        each_variant(get_order) { |mock| #{UsersTests::FETCH}; _(order["id"]).must_equal 42 }
        it("runs beside them") { _(1).must_equal 1 }
      end
    RUBY
    expect(ran.output).to include("3 runs, 3 assertions, 0 failures")
    ran = minitest(<<~RUBY)
      each_variant(GET_ORDER) { |mock| #{UsersTests::FETCH}; assert_equal 42, order["id"] }
      each_variant(#{UsersTests::ANOTHER}) { |mock| #{UsersTests::FETCH}; assert_equal 42, order["id"] }
    RUBY
    expect(ran.output).to include("3 runs, 3 assertions, 0 failures")
    expect(ran.passed).to be(true)
  end

  it "leaves a framework the names it has of its own, in a class that includes the shapes" do
    ran = minitest(<<~RUBY, before: "module Helpers; include PactJanus::Shapes; end")
      include Helpers
      def test_a_shape_of_its_own
        at = janus.interaction("time").request(method: "GET", path: "/")
                  .response(status: 200, body: { at: time("10:30:00"), on: boolean(true) })
        janus.execute(at) { |mock| assert_equal "10:30:00", JSON.parse(Net::HTTP.get(URI(mock.url)))["at"] }
      end
    RUBY
    expect(ran.output).to include("1 runs, 1 assertions, 0 failures, 0 errors")
    ran = rspec(<<~RUBY)
      include PactJanus::Shapes
      it "matches an argument" do
        listener = double
        expect(listener).to receive(:heard).with(boolean)
        listener.heard(true)
        expect([time("10:30:00"), boolean(true)]).to all(be_a(PactJanus::Shape))
        expect { time }.to raise_error(ArgumentError)
      end
    RUBY
    expect(ran.output).to include("1 example, 0 failures")
  end

  it "shares the class's Janus between tests in parallel" do
    ran = minitest(<<~RUBY)
      parallelize_me!
      6.times do |n|
        define_method("test_\#{n}") do
          interaction = janus.interaction("get \#{n}").request(method: "GET", path: "/\#{n}").response(status: 200)
          janus.execute(interaction) { |mock| Net::HTTP.get(URI("\#{mock.url}/\#{n}")) }
        end
      end
    RUBY
    expect(ran.output).to include("6 runs, 0 assertions, 0 failures, 0 errors")
    expect(JSON.parse(File.read(contract))["interactions"].size).to eq(6)
  end

  # Two tests run as ActiveSupport's parallel workers run them: in a fork each, whose exit nobody looks at.
  def forked(block)
    minitest(<<~RUBY, before: "Minitest.extensions.clear")
      def test_a = get("a")
      def test_b = get("b")
      def get(name)
        interaction = janus.interaction(name).request(method: "GET", path: "/\#{name}").response(status: 200)
        janus.execute(interaction) { |mock| #{block} }
      end
      def self.runnable_methods
        return [] if @forked
        @forked = true
        workers = %w[test_a test_b].map { |test| fork { r = new(test).run; puts r.failures; exit } }
        workers.each { |worker| Process.wait(worker) }
        []
      end
    RUBY
  end

  it "finalises in each process Rails' parallel tests fork", unless: Gem.win_platform? do
    ran = forked("Net::HTTP.get(URI(\"\#{mock.url}/\#{name}\"))")
    expect(ran.passed).to be(true), ran.output
    expect(JSON.parse(File.read(contract))["interactions"].map { |each| each["description"] }).to eq(%w[a b])
  end

  it "fails the run when a forked process's contract is withheld", unless: Gem.win_platform? do
    ran = forked("name == 'a' ? break : Net::HTTP.get(URI(\"\#{mock.url}/\#{name}\"))")
    expect(ran.output).to include("OrdersTest: No contract written")
    expect(ran.passed).to be(false)
  end

  it "says a fork cannot use the engine its parent started", unless: Gem.win_platform? do
    ran = minitest(<<~RUBY)
      each_variant(GET_ORDER) { |mock| #{UsersTests::FETCH} }
      def test_forks
        Process.wait(fork { begin; janus.execute(GET_ORDER) { nil }; rescue PactJanus::Error => e; puts e.message; end; exit! })
      end
    RUBY
    expect(ran.output).to include("this process was forked from the one that started janus-engine")
    expect(File).to exist(contract)
  end

  it "names a shape recorder after the test file, and finishes it after the tests" do
    observe = <<~RUBY.chomp
      shape_recorder.observe({ method: "GET", path: "/orders" }, PactJanus::RecordedResponse.new(status: 200))
    RUBY
    ran = run("shapes_spec.rb", <<~RUBY, "-S", "rspec")
      require "pact_janus/rspec"
      RSpec.describe "orders" do
        use_shape_recorder provider: "orders-api"
        it("lists") { #{observe} }
      end
    RUBY
    expect(ran.passed).to be(true), ran.output
    ran = run("shapes_test.rb", <<~RUBY)
      require "minitest/autorun"
      require "pact_janus/minitest"
      class ShapesTest < Minitest::Test
        use_shape_recorder provider: "orders-api"
        def test_lists = #{observe}
      end
    RUBY
    expect(ran.passed).to be(true), ran.output
    expect(File).to exist(File.join(@dir, "shapes/orders-api.provider-shape.json"))
    evidence = JSON.parse(File.read(File.join(@dir, ".janus/evidence/orders-api.json")))
    expect(evidence.to_s).to include("shapes_spec.rb", "shapes_test.rb")
    expect(evidence.to_s).not_to include(@dir)
  end
end
