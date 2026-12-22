# 0142 — Put the pact gem's 2.x API over the Ruby SDK, submitting its FFI calls

- **Status**: accepted
- **Date**: 2026-12-22
- **Plan tasks**: S6.1b6a; S6.1b6b, S6.1b6c, S6.1b6d and S6.1b6e build on it
- **Evidence**: pact-ruby at `bbce15b` (pact 2.1.2): its consumer DSL, matchers and generators (`lib/pact/`),
  its own specs of them and its two examples' HTTP consumer tests, which run on the facade
  (`sdks/ruby/facade/spec`); 54 probe tests run on the gem and on the facade, at V2, V3 and V4, each contract
  compared with `janus upgrade` of the gem's pact; RubyGems' download counts, read 2026-12-22;
  [ADR 0066](0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md),
  [ADR 0129](0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md),
  [ADR 0141](0141-release-the-ruby-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)

## Context

S6.1b6 is the Ruby SDK's compatibility facade. The pact gem has had two APIs. 1.x's is its own:
`Pact.service_consumer`, `has_pact_with`, `Pact.like`, over a mock service and a matcher written in Ruby. 2.0
(2026-03-18) replaced it with a DSL for RSpec over `pact_ffi`: `has_http_pact_between`, `new_interaction`,
`match_*`, and for a provider `http_pact_provider`. The plan left it to this decision which of them is ported.

Their use is far apart. All of 2.x's releases have 260,420 downloads, and the latest, 2.1.2, has 32,174. 1.67.5,
which came out a month before 2.0, has 3,280,778, and 1.x as a whole 39 million. Downloads count CI runs and not
suites, but the order is plain: nearly every Ruby suite there is was written with 1.x.

Their cost is far apart too. 2.x's builders make the calls `add-pact-interaction` already takes, so its facade is
a list of them. 1.x's make none: its facade would be a mock-service DSL, `Pact::Term` and friends, and a provider
side whose states are blocks in a class, each to be put over the engine by hand.

Running 2.1.2's tests beside the facade's found that the gem differs from what its own documentation says of it
in several places, all of them before the FFI:

- a path given a matcher matches no path, unless the matcher is `generate_from_provider_state`;
- a list as a body is served and recorded as `{ "value": [...] }`;
- a body is always JSON, whatever its `Content-Type`, so a text body never matches;
- a generator inside a matcher is written as Ruby's inspection of the object;
- the interactions of a test that failed stay in the file's pact, and are expected of every test after it;
- a generator makes up a new example on every run.

## Decision

1. **The facade is `pact_janus_facade`, a gem of its own that answers to `require "pact"`.** A suite moves by its
   `Gemfile` alone: the gem's files are `pact.rb`, `pact/rspec.rb` and the rest, and its module is `Pact`. Its
   gemspec is beside `pact_janus.gemspec`, so one `glob:` finds both (ADR 0141), and it has the SDK's version
   and depends on exactly that version. It is a gem apart because a project on the native DSL must not have a
   `pact.rb` on its load path. A bundle with both it and `pact` is refused when `pact` is required, since which
   one answered would be Bundler's order. Which name it ships under in pact-ruby is the graduation's to decide.
2. **It ports 2.x first.** The names, the matchers' and generators' classes and what they serialise to are
   pact-ruby's, under its MIT licence. `pact_ffi`, ActiveSupport and `rspec-mocks` are not dependencies.
3. **1.x is an item of its own, S6.1b6e**, after 2.x's. Its users are too many to leave out by silence, and its
   port shares nothing with this one but the engine session, so it is decided with a pilot suite in hand.
   Until then they move to the native DSL, or verify and publish as they do.
4. **An example's `execute` is an engine session.** The builders record their FFI calls; `execute` starts the
   engine, adds each interaction the example built, arms its one variant, runs the block, reports the verdict
   (ADR 0064), and has the engine merge `<consumer>-<provider>.janus.json` into `pact_dir` (ADR 0065). The
   example's interactions are then forgotten whatever became of it.
5. **Where the gem does not do what a test says, the facade does what the test says.** Each of the six
   differences above is done as written: the path is matched, the list is a list, a body is read as its
   `Content-Type` says, a generator is a generator, a failed test leaves nothing behind, and an example is the
   same on every run, so that a second run's contract merges and is not a `contract-conflict`. None can fail a
   test the gem passed, except one that passed by expecting `{ "value": [...] }`. Each is an `adapted` row.
6. **Nothing is added to the contract for it.** `reference` is accepted and recorded nowhere, as ADR 0129 has it.
7. **What is not ported is refused by name**, with the staged plan's item: `has_message_pact_between` and the
   plugin kinds as a group begins, a provider's declarations as the file loads.
8. **Its conformance cases are the `pact-ruby` facade's.** A subject is an RSpec file that requires
   `pact/rspec`, run by `rspec --tag pact` in a process and directory of its own.
9. **S6.1b6 is split into five**: a, this decision's; b, messages; c, plugins and gRPC; d, the provider side;
   e, 1.x.

## Alternatives considered

- **Put the facade in `pact_janus` itself**, as `pact_janus/pact`, as pact-js's is `pact-janus/pact`. One gem
  fewer. But Ruby has no import to change: a suite says `require "pact/rspec"` and `Pact::Matchers`, so every
  file would change, and `spec_helper.rb`, and what it `include`s.
- **Port 1.x first, by its use.** It would reach more suites. But a 1.x suite's own upgrade path is 2.x, whose
  port is nearly free, and 1.x's behaviours, a mock service shared by a suite and written in Ruby, are the ones
  with no engine to compare with. The cheap half first tells us whether any Ruby suite comes.
- **Copy the gem's bugs**, as a compatibility layer usually does. The contracts would be what `janus upgrade`
  writes of the gem's pacts in every case. But a list wrapped in `value` is a contract no provider meets, and a
  path matcher that matches nothing is a test no suite has.
- **Call `pact_ffi` and upgrade its pact.** Nothing would be ported. But the suite would run today's matching
  engine and not Janus's, and would carry its native library.

## Consequences

Easier: a 2.x suite's HTTP tests move by a change to one `Gemfile`, and run in about 20 ms each, engine
included. The FFI's quirks stay in one place, the engine's `legacy/builder`.

Harder: two gems to build, check and keep at one version. `pact_janus_facade` cannot be in a bundle with the
gem it replaces, so a project with HTTP tests on the engine and message tests on the gem needs two `Gemfile`s
until S6.1b6b.

Committed to: the module `Pact` and `pact/rspec`; the fixed examples, since changing one would conflict with
contracts already written.

Tripwire: if the gem's 2.x fixes one of the six differences another way, its row and the facade follow it. If a
1.x suite's owner asks before S6.1b6b is started, S6.1b6e goes first.
