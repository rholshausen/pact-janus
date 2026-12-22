# 0143 — Port the pact gem's provider tests over the Ruby SDK's `Verifier`

- **Status**: accepted
- **Date**: 2026-12-23
- **Plan tasks**: S6.1b6d
- **Evidence**: pact-ruby at `bbce15b` (pact 2.1.2): its provider DSL (`lib/pact/provider/`, `lib/pact/rspec/`) and
  its own five provider tests, of a Rails test app, which run on the facade against the pacts the gem
  writes and against the contracts the facade records (`sdks/ruby/plugin-tests`); 34 probe suites run on the
  gem and on the facade, comparing what the provider was asked, what each handler was given and in what order,
  and what failed;
  [ADR 0132](0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md),
  [ADR 0140](0140-finalise-a-ruby-suite-after-its-group-or-its-run-and-raise-a-blocks-failed-expectations-inside-it.md),
  [ADR 0142](0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md)

## Context

The pact gem 2.x declares a provider's test as `http_pact_provider "Animal Service", opts: { app: }`, with its states
and its message handlers beside it. That is one RSpec example, which starts up to four servers, calls the FFI's
verifier, and fails when it does: the application's, one for the states' callbacks, one that turns a message into an
HTTP answer, and a proxy in front of the broker.

The SDK's `Verifier` (S6.1b3) already serves handlers for a run and prints its report. What it does not have is what
the gem's suites rely on: an application given as a Rack object, a provider reached over HTTP and gRPC in one run,
hooks around every state, environment variables, and a handler that returns a message as text.

The last had no answer. A String is a message's octets, and the engine reads octets by their type. The gem's
handlers seldom name one: its consumer side writes the type into the parameters of the message's states, as
`contentType`, and its provider side reads it back. ADR 0142 records a state's parameters as the test gave them, so
the facade's contracts have no such parameter. The engine knows the type, since the pact and the contract both say
what the message is expected to be, and told no hook.

The probes found that the gem differs from what its own tests say in several places:

- every variable that holds a list (`PACT_CONSUMER_VERSION_TAGS` and two others) raises a `NoMethodError`;
- a variable that is `false` does not turn off an option that is on;
- a handler that raises is retried for 127 seconds, and what it raised is not said;
- metadata that is `nil`, or a number, fails the message;
- a message nothing handles is answered `{}`, which a loose pact passes;
- one of its own five tests names a provider whose pact has no interaction its filter admits, and passes having
  verified nothing.

## Decision

1. **A suite's example is one run of the SDK's `Verifier`**, as pact_verifier's call is (ADR 0132). The facade gives
   it every transport's binding whole, gRPC's `optional` until a plugin provides it (ADR 0111), and the gem's own
   options as the protocol spells them. It fetches, compares and publishes nothing itself, and has none of the gem's
   servers but the provider's.
2. **The facade serves the provider**: a Rack application by WEBrick, and gRPC services by Gruf, on the loopback
   interface while the example runs. `rack` and `webrick` are the facade's dependencies. `gruf` is the suite's, and so
   is `rackup`, which serves Rack 3 and which Rack 2 does not need.
3. **Handlers run on the test's thread**, as the SDK's do (ADR 0126), where the gem ran them on a server's.
4. **The engine says what type a message is expected to be.** A hook's context has it as
   `interaction.pact-message.content-type`: a pact's contents' type, and a contract's recorded metadata's
   `contentType`, or else its body's declared type. The facade labels a String with it when the handler names no
   type. It is the engine's to say because no SDK reads a pact, and any producer that has octets and no type
   needs the same.
5. **Where the gem does not do what a test says, the facade does what the test says** (ADR 0142 decision 5). Lists
   are read from their variables, with commas between them, and selectors as JSON; `false` is false; metadata is
   compared as given, with a `nil` value an empty text. Several states are torn down in reverse, as
   the engine does it, and a state with only a `tear_down` has the suite's hooks around it too.
6. **A test may fail that the gem passed in two cases**, both of which had verified nothing: a run whose filter
   admits no interaction (ADR 0041), and a message no handler answers. This is the one departure from ADR 0142's "none
   can fail a test the gem passed".
7. **A `tear_down` that raises fails the test**, as in the gem. The engine warns of it, since the provider has
   answered by then (lifecycle-hooks spec §3.7), so the facade keeps what was raised and raises it after the run.
   A result already published stands.
8. **The gem's global hooks are not called for an interaction with no state**, which has no state-setup point. It is
   the row ADR 0132 and pact-js's facade have for theirs.
9. **The gem's own tests run as its users run them**: `rake pact:verify`, in a process of their own, with its Rails
   test app. Its test that verified nothing is given the provider whose pact its filter admits.

## Alternatives considered

- **Record the message's type in its states' parameters**, as the gem does. The gem's code would then work
  unchanged. But a contract would hold a parameter no test wrote, ADR 0142 having left it out for that reason,
  and only this facade would read it.
- **Take a String to be JSON unless its handler says otherwise.** It is right for most messages. But a protobuf
  message would then be read as text and fail, and the gem's Kafka test does exactly that.
- **Let the engine label a produced body that has no type itself.** No SDK would need to. But a producer that forgot
  a type is a fault today's verifier finds (ADR 0138), and that would hide it. A facade whose gem answered for its
  handlers may do so; the SDK's own `message` does not.
- **Mount the application in the test's process with no server**, as `rack-test` does. It would be quicker by a socket.
  But the engine sends the requests, and an application under a server is what the provider deploys.
- **Fail nothing the gem passed**, by passing a run that verifies nothing. ADR 0041 refused that for every host.

## Consequences

Easier: a 2.x suite moves by its `Gemfile`, both sides together, and one bundle holds them. A handler's failure is
said at once and in its own words, and a handler sees the test's database transaction.

Harder: two servers the facade must start and stop well, on every Ruby and Rack it supports. The facade layer's
budget goes from 1140 lines to 1600, since a provider's options and servers are code no engine can hold.

Committed to: `pact-message.content-type` in the hook context, which any hook may now read.

Tripwire: if a suite needs a state's values from what `set_up` returns, `provider_state` passes them on, since the gem
ignores them and no suite can depend on that.
