# 0118 — Set up a plugin's contents as the library that asked does, and name a plugin without its version

- **Status**: accepted
- **Date**: 2026-12-01
- **Plan tasks**: S5.2f4 (pact-jvm's plugin DSL); S2.5d, which builds on its `PactBuilder`
- **Amends**: [ADR 0070](0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md)
  decisions 2, 5 and 6, and
  [ADR 0117](0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)
  decision 5, which gains an option
- **Evidence**: pact-jvm 4.7.7 (the code ported as 4.7.8, but for its version) run with the pinned CSV,
  protobuf and MATT plugins: pact-plugins' CSV and gRPC consumer tests at `d8d4230`, unchanged, and
  probes of what its set-up does (below); pact-jvm's `PactBuilder`, `PluginMockServer`,
  `PactConsumerTestExt`, `V4HttpParts` and `deepMerge`; pact-plugins' JVM driver's
  `configureContentMatcherInteraction`; `pact_ffi` 0.5.6's `src/plugins/mod.rs`;
  [ADR 0115](0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md),
  [ADR 0116](0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)

## Context

pact-jvm's plugin tests use its V4 `PactBuilder`: `usingPlugin`, `expectsToReceive(description, type)`,
`with(Map)` and `toPact`. `with` asks the plugin to configure the interaction there and then. On the
facade, a `@Pact` method runs before its session exists, and the steps of S5.2f2 have the engine ask the
plugin. Those steps set up the plugin's answer as `pact_ffi` does. pact-jvm uses another driver, and does
it differently:

| | `pact_ffi` | pact-jvm |
|---|---|---|
| An HTTP interaction's plugin configuration | the last part's, for both parts | each part's own, under `request` and `response` |
| Configuration given for several parts of a message | the last part's | merged into itself, so each list in it is repeated: a gRPC pact's `expectations.response` has two entries for one response |
| A body's `Content-Type` header, when it has none | the type the test named | the type the plugin answered with, written `text/csv; charset=UTF-8` |
| `request.headers` given with contents | (no such call) | replaces every header, the one the contents added too |
| An asynchronous message's metadata rules | not read | kept |
| The pact configuration | the answer's | the answer's and each content's, and none if no content has configuration |
| A type no plugin claims | `contents`, or the whole text | `body`, as a core content matcher reads it |

The first row changes verdicts. With two CSV bodies, one with a header row and one without, the FFI's
set-up would compare the request by the response's configuration.

Three more things differ:

- pact-jvm's tests rarely give a plugin's version, and the newest one installed is loaded. The
  `using_plugin` step and the bridge both require a version.
- pact-jvm passes `@MockServerConfig(transportConfig)` to a plugin's mock, in its test context.
- pact-jvm judges a mock by its shutdown alone. Its MATT mismatch test **passes and writes a pact**, as
  ADR 0117 expected.

## Decision

1. **`interaction_contents` may name the library whose set-up it wants.** Its optional `library` is
   `pact-jvm`; without it, the set-up is the FFI's. Any other value is refused. The engine does the
   set-up, in `engine/kernel/src/legacy/builder/`, because only it knows which plugin claims a type. It
   is ported from pact-jvm and the JVM driver, and does everything in the table's last column, the
   repeated lists included. A facade's contract is then what `janus upgrade` writes from pact-jvm's pact,
   which is how S2.5b's facade is held to pact-jvm.
2. **`interaction_contents` also takes `content_type_header`,** which `with_binary_body` already has. When
   it is `false`, no header is added. The facade sends `false` for contents whose headers a later or the
   same `with` replaced.
3. **The facade ports the part of `PactBuilder` that plugin tests use:** `usingPlugin`, `given`,
   `expectsToReceive(description, type)`, both `with`s, `toPact`, `comment`, `addMetadataValue`,
   `filePath`, `textFile` and the calls that switch to the older DSLs. An interaction type is found as
   pact-jvm's catalogue finds it, by any trailing part of its key. A body given as a `DslPart` keeps its
   own rules, with no plugin asked. The `expectsToReceive…Interaction` builders are still S2.5d's.
4. **Contents are sent with each map's members in name order,** which is how pact-jvm writes JSON.
   `Map.of` has a different order on every run, so a body recorded in its order would differ on every run
   (ADR 0070 decision 3).
5. **A message's test is given what the engine configured.** Its `V4Interaction.SynchronousMessages` or
   `AsynchronousMessage` is filled from `serve-variant`'s `parts` before the test runs. With no mock, a
   plugin's generated values are filled in them, where pact-jvm gives the contents as written. The facade
   never has an HTTP interaction's contents, so it does not give them to a test. What a plugin refuses,
   and a plugin that cannot be loaded, fail the test when its interactions are added. In pact-jvm they
   fail in the `@Pact` method.
6. **`@MockServerConfig(implementation = Plugin, registryEntry = …)` starts the plugin's mock,** which
   serves every interaction of the provider's pact. The last part of `registryEntry` names the
   transport. An HTTP interaction in that pact is refused by name: pact-jvm gives it the plugin's
   transport and writes it untested. `tls` is still refused, and so is any other named implementation.
7. **A plugin may be named without its version.** `using_plugin`'s `version` is optional, and the bridge's
   second argument is too: without one, the driver loads the newest installed. The contract records the
   version that was loaded, as it always has. In one session, a version is refused only if it is neither
   the one asked for before nor the one that was loaded.
8. **A plugin's mock takes `transport-config`,** a serve option holding an object. The bridge gives it to
   the plugin as `transport_config` in the test context, where both drivers document it.
9. **The facade's verdict is ADR 0117's, not pact-jvm's.** The bridge reads the results before it shuts
   the mock down, so a MATT mismatch fails the test. The facade reproduces what pact-jvm records, but
   not a false pass.
10. **The plugin bridge is the one `JANUS_PLUGIN_BRIDGE` names.** pact-jvm's annotations have nowhere to
    name one. The SDK's `Engine`, which the facade runs on, adds it to a session as `Verifier` adds it to
    a run.

## Alternatives considered

- **Use the FFI's set-up for both libraries.** It needs no new member, but the request of a test with two
  differently configured bodies would be compared wrongly. Every gRPC and most CSV contracts would also
  differ from the upgraded pact.
- **Give the engine an operation that only configures contents, and port pact-jvm's set-up to Java.**
  `with` could then ask the plugin as pact-jvm does, and a test could read an HTTP interaction's
  contents. But the facade would have to decide which plugin claims a type, read the plugin's rules and
  generators, and submit its configuration. That is plugin logic in an SDK.
- **Merge the configuration without repeating its lists.** It would be tidier than pact-jvm's, and the
  plugin accepts either. But the contract would then differ from the one its pact upgrades to, and a
  team using both would get a `contract-conflict`.
- **Judge by the shutdown, as pact-jvm does.** The MATT false pass would come with it.
- **Require a version.** Nearly every pact-plugins JVM example leaves it out, so they would not move by
  changing their imports.

## Consequences

- pact-plugins' CSV and gRPC consumer tests are S5.2f4's exit, and run on the facade with only their
  imports changed.
- A contract recorded without naming a version holds whichever version was installed. Another machine
  with a newer plugin records a different one, and merging the two is a `contract-conflict`, as it would
  be a different pact. A team that wants the same contract everywhere names the version.
- The builder now follows two libraries. Each is a port of code that can change, and a changed pact-jvm
  shows up as a contract that no longer matches its upgraded pact.
- **Tripwire**: pact-jvm stops repeating the lists. Decision 1's set-up has to follow, and contracts
  recorded before then would conflict with those recorded after.
