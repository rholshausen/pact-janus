# 0117 — A plugin transport's mock is started with what it serves, and judged once, as it stops

- **Status**: accepted; a mock's options (decision 5) gain `transport-config` in
  [ADR 0118](0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md)
- **Date**: 2026-12-01
- **Plan tasks**: S5.2f3 (a plugin transport's mock); S5.2f4, which starts one from pact-jvm's DSL
- **Amends**: [ADR 0069](0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md),
  for a kind that hosts its own mock: when a variant is armed, how long for, and which arming an
  arrival goes to
- **Evidence**: the pinned protobuf 0.8.1 and MATT 0.1.1 plugins' mocks, run through pact-plugin-driver
  1.2.7 (below), and their sources; the driver's `start_mock_server_v2`, `get_mock_server_results` and
  `shutdown_mock_server`; pact_mock_server 2.2.6's `server_manager.rs`; `pact_ffi` 0.5.6's
  `pactffi_create_mock_server_for_transport`; pact-js at `8a8f27a9` (`src/v4/message`), and pact-js 17.1.4
  (pact-core 20.2.0) and the facade run on the same 14 gRPC and MATT scenarios; pact-jvm's
  `PluginMockServer`; [ADR 0062](0062-run-the-engines-background-work-on-threads-its-embedding-provides-and-serve-mocks-with-hyper.md),
  [ADR 0064](0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md),
  [ADR 0074](0074-redact-credentials-from-what-the-engine-records-and-reports.md),
  [ADR 0111](0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md),
  [ADR 0115](0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)

## Context

ADR 0115 left one question open. A Janus mock is started first and armed later, one variant at a time,
and the engine matches each arrival. A plugin's mock works the other way round. `StartMockServer` takes
the whole pact before it listens. The plugin then matches and answers every request itself, and the test
is judged from what the plugin says afterwards. The engine never sees a request.

**What the plugins do.** Run on their own mocks:

| | protobuf (gRPC) | MATT (TCP) |
|---|---|---|
| What its mock serves | the pact it is given | what that plugin process last configured, whatever the pact says |
| Results with no request made | "Did not receive any requests for path '…'" | none, so the test passes |
| Results after a mismatch | each mismatch, for the route and not for an interaction | the mismatch |
| What `ShutdownMockServer` answers after a mismatch | the same results | `ok` |
| Results after shutdown | "Did not find any mock server results" | not asked |

So results must be read before the mock is shut down. The shutdown's own answer is not enough: pact-jvm
judges by it, and MATT's says `ok` after a mismatch. pact-js judges by `GetMockServerResults`. A mock
also has to run in the plugin process that configured its interactions.

**What today's libraries do.** The mock server manager first gives its transport to every interaction
that has none, which is the only way an interaction configured through the FFI gets one. It then starts
the plugin's mock with no test context and no TLS. pact-js's transport `config` never reaches the
plugin. When the plugin finds anything, the whole test fails and nothing is written, whichever
interaction it was about.

## Decision

1. **A transport kind may host its own mock.** It declares `hosts: true`, and its serve instance is then
   given what it serves when it starts. It matches and answers requests itself, and says what it found
   when it stops. The engine runs no exchange loop for it and never sends it `poll-inbound`, `reply` or
   `dispose`. It therefore needs no `background` capability, and its arrivals are no
   `consumer-session/exchange` events.
2. **Arm first, then start.** `start-transport` for such a kind serves every armed variant of that kind.
   `transport/start` carries them as `exchanges`: for each, the parts a verifier would give `prepare`.
   With nothing armed, `start-transport` is refused. While the mock runs, so is `serve-variant` for its
   kind, because the mock cannot take any more. Both are `operation-unsupported`, and the message says
   which order is needed.
3. **The mock is judged once, as it stops.** `transport/stop` answers `reply`, the kind's answering part,
   as a driven `send` does. The engine runs each served variant's own plan over it, so a plugin's verdict
   is read by the bridge's `verdict` action in both roles (ADR 0111 decision 3). The first
   `report-variant` for any variant the mock serves stops it, and `finalise` stops one that no report
   has. The verdict is about the whole mock, so it is the result of every variant it served, as today it
   is the whole test's. A later report changes a variant's test verdict and never the mock's.
4. **A mock that cannot be judged verified nothing.** If `stop` fails, or answers without its answering
   part, every variant it served fails and says why. That includes a mock lost with its process (ADR 0108
   decision 4).
5. **The bridge asks for the results, then shuts the mock down.** What either call finds counts, so
   nothing a plugin reports is lost. Each mismatch is located `at` the plugin's path, and each error is
   kept as the plugin wrote it. If neither finds anything, the verdict is `ok`, which is how today's
   driver reads an answer with no results. The mock is started as today's is, with one v4 pact of every
   exchange's interaction and their plugins' configurations merged. The host is resolved to an address
   first, as the FFI does. A serve instance's options are `host` (`127.0.0.1` by default) and `port` (`0`
   by default).
6. **A facade names the transport as a step.** `create_mock_server_for_transport` (`transport`), named
   after the FFI call, does what that call does to the interaction: it gives it the transport if it has
   none. It is refused unless one of the interaction's plugins provides that transport. There, the FFI
   logs an error and answers `-3`. pact-js runs the test with that as its port (`4294967293`), then
   rejects with "Error in native callback". The mock is still started by
   `start-transport`.
7. **A test is also given the message it configured,** as pact-js gives it. `serve-variant` answers
   `parts` for a converted message over a transport that hosts its mock: each body's octets as the plugin
   wrote them. They are only for the test to read, so unlike ADR 0067's they do not exercise the variant.
   The mock does.
8. **pact-js's `startTransport` serves every message added since the last `executeTest`,** because
   pact-js gives the mock its whole pact. HTTP interactions are left out: a plugin's mock does not serve
   them, and today they are written to the pact untested. `config` is accepted and has no effect, as
   today.
9. **No credential a plugin repeats is reported.** The mock's caller is the consumer under test, and the
   engine does not see what it sent. When a mismatch is `at` a credential member (§5.8), the engine
   removes its `expected` and `actual` values from everything it reports. It also removes the values the
   recorded pact holds under those members (ADR 0074 decision 7).
10. **The recorded pact names the session's consumer and provider,** as an upgraded pact's names its own,
    because a plugin of interface version 2 is given both.

## Alternatives considered

- **Have the engine match, and use the plugin only to frame requests.** This would keep ADR 0069 as it
  is, but the plugin interface has no such operation. Only the plugin knows how to speak gRPC.
- **Start the mock in `start-transport` as now, and restart it each time a variant is armed.** The mock
  would lose its results each time, and a client may already be connected to it. A plugin closes its
  listener after it answers the shutdown, so the port cannot be relied on.
- **Start one mock per interaction.** Each could then be judged alone, but a client is given one address
  and may call several methods.
- **Share out the plugin's results by route.** A result's `path` is in the plugin's own words, and one
  route may have several interactions.
- **Add an operation to read results while the mock runs.** A host could then report variants one at a
  time, but the first report would fail each route not yet called. A mock judged once has one answer.
- **Judge by `ShutdownMockServer` alone,** as pact-jvm does. With MATT, a test with a mismatch passes.
- **Fail a mock whose plugin did not say it was called.** The plugin interface cannot say so. Every MATT
  test would fail.

## Consequences

- A gRPC test on the facade passes and fails as it does on pact-js, and its failure also says which
  route got no request. pact-js prints a plugin's mismatches and drops its errors.
- Some verdicts rest on the plugin alone. MATT's mock passes a test that never calls it, and its variant
  is `verified`, as its test passes today.
- The contract form does not change. The recorded pact's bytes must also be the same on every run, or
  running a suite again would be a `contract-conflict`.
- A component other than a bridge may host its mock, but a session can only arm what it can name in
  `exchanges`, and no native DSL does.
- **Tripwire**: a plugin whose mock must serve variants one at a time, or that reports results by
  interaction. Decision 3 would then report its verdict too widely.
