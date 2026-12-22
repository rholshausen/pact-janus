# Pact Janus for Ruby

Contract tests for Ruby, on the Pact Janus engine. A consumer test describes what it needs from a provider as
**shapes** (an `integer`, an `optional` member, a list `each_like` an element), runs its own client against a
mock once per variant those shapes allow, and records a contract. A provider test verifies that contract
against the running provider. The matching, the variants and the contract are the engine's: the gem
`pact_janus` is a thin layer that speaks the engine's protocol, with no matching logic of its own.

It needs Ruby 3.2 or later, and depends on no other gem. It incubates in this repository and graduates into
pact-ruby ([ADR 0139](https://github.com/rholshausen/pact-janus/blob/main/Documentation/decisions/0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md)).
Until then it is released here, not on RubyGems.

## Installing it

Bundler depends on it through its release's tag. In the `Gemfile`:

```ruby
group :test do
  gem "pact_janus", git: "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec"
end
```

The [releases page](https://github.com/rholshausen/pact-janus/releases) lists the versions. Keep the `git:`:
without it, Bundler asks RubyGems for a gem of that name, which would not be this one.

- The release also carries `pact_janus-<version>.gem`, for a bundle that keeps its gems in `vendor/cache`. It has
  a `SHA256SUMS` and build attestations (`gh attestation verify <file> --repo rholshausen/pact-janus`).
- Bundler checks this whole repository out. On Windows, a bundle in a deep directory may need
  `git config --global core.longpaths true`.

### The engine

The gem does not hold the engine. It runs `janus-engine`, the release its version pins, which it downloads on
first use and refuses unless the file's SHA-256 is the pinned one. It never looks on the `PATH`.

| Variable | What it does |
|---|---|
| `JANUS_ENGINE` | The `janus-engine` executable to run instead (`engine:` names one in code) |
| `JANUS_ENGINE_CACHE` | Where downloaded engines are kept (default: `pact-janus/engines` in the user's cache directory) |
| `JANUS_ENGINE_MIRROR` | A server to download the engine from instead of GitHub |

A CI job that cannot reach GitHub at test time caches `JANUS_ENGINE_CACHE`, or names an engine it fetched earlier
with `JANUS_ENGINE`.

## A consumer test

With RSpec:

```ruby
require "pact_janus/rspec"

RSpec.describe OrdersClient do
  include PactJanus::Shapes

  use_janus consumer: "web-app", provider: "orders-api"

  it "reads an order" do
    get_order = janus.interaction("get an order")
                     .given("an order exists", id: "42")
                     .request(method: "GET", path: "/orders/42", headers: { Accept: "application/json" })
                     .response(status: 200, body: {
                       id: integer(42),
                       status: any_of("PENDING", "SHIPPED"),
                       shippedAt: optional(datetime("2026-07-30T10:00:00Z")),
                       items: each_like({ sku: string("SKU-1"), quantity: integer(1) })
                     })
    janus.execute(get_order) do |mock|
      expect(OrdersClient.new(mock.url).order(42).id).to eq(42)
    end
  end
end
```

With Minitest, `require "pact_janus/minitest"` gives a test class the same `use_janus`.

`execute` runs the block once for each **variant** the engine selects from the shapes: here with `shippedAt`
present and absent, with each `status`, and with one item and two. Plain values are compared exactly. A
variant whose block raises, or whose request the mock did not match, fails the test, the others still run, and
the engine then withholds the contract. After the group's last example, `use_janus` ends the session, and the
engine writes `contracts/web-app-orders-api.janus.json` under the working directory, merging what every test
file that names the same consumer and provider records. A withheld contract fails the run.

`each_variant(interaction) { |mock| … }`, in the group or class, makes each variant a test of its own. A message
is described with `janus.message(description).contents(metadata:, body:)`, and `execute` hands the block each
variant's message.

## A provider test

```ruby
require "pact_janus"

RSpec.describe "the orders API" do
  it "satisfies its consumers" do
    verifier = PactJanus::Verifier.new(provider_url: "http://127.0.0.1:9292",
                                       pacts: "contracts/web-app-orders-api.janus.json")
    verifier.state("an order exists") { |params| Order.create!(id: params["id"]) }
    expect(verifier.verify.status).to eq("verified")
  end
end
```

`verify` runs one verification of every interaction and variant the contracts record, calling the test's state
handlers, request filters (`request_filter`) and message producers (`message`) on the test's own thread, and
prints the engine's report. It returns the result when everything verified, and raises
`PactJanus::VerificationFailedError` naming each mismatch otherwise. `broker:` fetches the contracts from a
Pact Broker, and `options:` can ask for the results to be published there. It reads today's v1–v4 pact files
too.

## A suite written with the pact gem

`pact_janus_facade`, a second gem of the same release, has the API of the pact gem 2.x, for consumer and provider tests.
It takes that gem's place in the `Gemfile`, and the tests stay as they are:

```ruby
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

The migration notes, for
[consumer tests](https://github.com/rholshausen/pact-janus/blob/main/Documentation/consumer-test-migration.md#pact-ruby)
and for
[provider tests](https://github.com/rholshausen/pact-janus/blob/main/Documentation/provider-test-migration.md#pact-ruby),
give each call's verdict: kept, adapted or dropped. A test that uses a pact plugin, gRPC's included, needs
`JANUS_PLUGIN_BRIDGE` to name the engine release's `janus-plugin-bridge`. The gem's 1.x API is not in it.

## Logging

`logger:` is a `Logger` (`Rails.logger`, say) that gets the engine's log and the SDK's, each event at its own
level. Without one, both go to standard error from `warn` up. `RUST_LOG`, when it is set, wins.

## More

- [The user guide](https://rholshausen.github.io/pact-janus/), with every example in this SDK's language beside
  the others: consumer tests, variants, messages, provider verification, the Pact Broker.
- [`STYLE.md`](STYLE.md): how this SDK spells each primitive, its errors, test-framework integration,
  verification and packaging, and where it deviates from the specification.
- [The conformance suite](https://github.com/rholshausen/pact-janus/blob/main/conformance/README.md), which holds
  every Janus SDK to one behavioural specification.

## Developing it

```bash
bundle install
bundle exec rspec      # the conformance suite included
bundle exec rubocop
```

The specs run against `JANUS_ENGINE`, or the pinned release with `JANUS_ENGINE_RELEASE=1`, or else build this
tree's `janus-engine`. `lib/pact_janus/generated/` is generated from the protocol's schemas and never edited:
`cargo run -p pact_janus_bindings -- generate --only ruby` from the repository's root. A change to what the DSL
does starts in the behavioural specification. Every source file belongs to a layer in `thinness.json`, and
`cargo run -p pact_janus_thinness -- check` holds the hand-written layers to their budgets. `release-check/` is a
bundle outside the SDK that depends on a release and uses it. `facade/` is the pact gem's API, whose
specs `bundle exec rspec` runs too, and `plugin-tests/` its tests that run a pact plugin, which its README says how
to run.
