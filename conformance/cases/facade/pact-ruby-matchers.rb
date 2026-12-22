# frozen_string_literal: true

# The pact gem's matchers: each in a reply's body, read back from the mock as its example.

require "pact/rspec"
require "json"
require "net/http"

RSpec.describe "the pact gem's matchers", :pact, pact_entity: :consumer do
  has_http_pact_between "ruby-web-app", "matchers-api"

  # The body the mock serves for one a matcher describes, as JSON reads it.
  def served(body)
    new_interaction(RSpec.current_example.description)
      .with_request(method: :get, path: "/value")
      .will_respond_with(status: 200, body:)
      .execute { |mock| JSON.parse(Net::HTTP.get(URI("#{mock.url}/value"))) }
  end

  it "exact values" do
    expect(served({ a: match_exactly("x"), b: match_exactly({ "n" => 1 }), c: 3 }))
      .to eq("a" => "x", "b" => { "n" => 1 }, "c" => 3)
  end

  it "types" do
    expect(served({ a: match_type_of("x"), b: match_type_of([1, 2]), c: match_type_of({ "d" => true }) }))
      .to eq("a" => "x", "b" => [1, 2], "c" => { "d" => true })
  end

  it "text" do
    expect(served({ any: match_any_string, given: match_any_string("Husky"), part: match_include("ell"),
                    code: match_regex(/[a-z]{2}/i, "AB"), id: match_uuid, at: match_iso8601 }))
      .to eq("any" => "any", "given" => "Husky", "part" => "ell", "code" => "AB",
             "id" => "e1d01e04-3a2b-4eed-a4fb-54f5cd257338", "at" => "2024-08-12T12:25:00.243118+03:00")
  end

  it "numbers and booleans" do
    expect(served({ i: match_any_integer, d: match_any_decimal(1.5), n: match_any_number(7), b: match_any_boolean(false) }))
      .to eq("i" => 10, "d" => 1.5, "n" => 7, "b" => false)
  end

  it "dates and times" do
    expect(served({ dt: match_datetime("yyyy-MM-dd HH:mm:ss", "2020-05-21 16:44:32"),
                    d: match_date("yyyy-MM-dd", "2020-05-21"), t: match_time("HH:mm:ss", "16:44:32") }))
      .to eq("dt" => "2020-05-21 16:44:32", "d" => "2020-05-21", "t" => "16:44:32")
  end

  it "lists" do
    expect(served({ orders: match_each({ id: match_any_integer(1) }), pairs: match_each("a", 2),
                    words: match_each_regex(/\w+/, %w[ab cd]), counts: match_each_value([1, 2], match_any_integer(1)) }))
      .to eq("orders" => [{ "id" => 1 }], "pairs" => %w[a a], "words" => %w[ab cd], "counts" => [1, 2])
  end

  it "maps" do
    expect(served({ values: match_each_value({ "k1" => 1 }, match_any_integer(1)), types: match_each_value({ "k1" => "v" }),
                    both: match_each_kv({ "k1" => { n: match_any_integer(1) } }, match_regex(/k\d/, "k1")) }))
      .to eq("values" => { "k1" => 1 }, "types" => { "k1" => "v" }, "both" => { "k1" => { "n" => 1 } })
  end

  it "versions and content" do
    expect(served({ version: match_semver("1.2.3"), note: match_not_empty("abc"), type: match_content_type("text/plain") }))
      .to eq("version" => "1.2.3", "note" => "abc", "type" => "text/plain")
  end

  it "keys, with the values left open" do
    expect(served({ m: match_each_key({ "k1" => "v" }, match_regex(/k\d/, "k1")) })).to eq("m" => { "k1" => "v" })
  end
end
