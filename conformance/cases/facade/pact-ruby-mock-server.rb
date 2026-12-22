# frozen_string_literal: true

# The pact gem's mock server: an example's own, checked as its block ends.

require "pact/rspec"
require "net/http"
require "socket"

# Any free port, for a mock told which to use.
FREE_PORT = TCPServer.open("127.0.0.1", 0) { |server| server.addr[1] }

RSpec.describe "the stock API", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "stock-api"

  def count(description, path)
    new_interaction(description).with_request(method: :get, path:).will_respond_with(status: 200, body: { count: 3 })
  end

  def get(mock, path) = Net::HTTP.get_response(URI("#{mock.url}#{path}"))

  it "answers what the block does" do
    answer = count("a count", "/count").execute do |mock|
      2.times { expect(get(mock, "/count").body).to eq('{"count":3}') }
      expect(mock.url).to eq("http://#{mock.host}:#{mock.port}")
      expect(mock.transport).to eq("http")
      :counted
    end
    expect(answer).to be(:counted)
  end

  it "serves every interaction the example built" do
    count("a count of books", "/count/books")
    count("a count of pens", "/count/pens")
    execute_http_pact do |mock|
      expect(get(mock, "/count/pens").code).to eq("200")
      expect(get(mock, "/count/books").code).to eq("200")
    end
  end

  it "forgets what it is told to" do
    count("a count nobody asks for", "/count/none")
    reset_pact
    count("a count after a reset", "/count/after").execute { |mock| get(mock, "/count/after") }
  end
end

RSpec.describe "the billing API", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "billing-api", opts: { mock_host: "127.0.0.1", mock_port: FREE_PORT }

  def invoice(description = "an invoice")
    new_interaction(description).with_request(method: :get, path: "/invoices/1").will_respond_with(status: 200)
  end

  def get(mock, path) = Net::HTTP.get_response(URI("#{mock.url}#{path}"))

  it "listens where it is told to" do
    invoice.execute do |mock|
      expect([mock.host, mock.port]).to eq(["127.0.0.1", FREE_PORT])
      get(mock, "/invoices/1")
    end
  end

  it "fails a request that does not match" do
    invoice("a mismatched invoice").execute { |mock| get(mock, "/invoices/2") }
  end

  it "fails an interaction never called" do
    invoice("an uncalled invoice").execute { |mock| mock }
  end

  it "fails with what the block raised" do
    invoice("a raising invoice").execute do |mock|
      get(mock, "/invoices/1")
      raise "the client read the invoice wrongly"
    end
  end

  it "has what the block raised as its cause" do
    expect { invoice("an uncalled raising invoice").execute { raise "the client gave up" } }
      .to raise_error(Pact::Consumer::HttpInteractionBuilder::InteractionMismatchesError) { |error|
        expect(error.cause.message).to eq("the client gave up")
      }
  end

  it "executes once" do
    once = invoice("an invoice read once")
    once.execute { |mock| get(mock, "/invoices/1") }
    once.execute { |mock| get(mock, "/invoices/1") }
  end
end
