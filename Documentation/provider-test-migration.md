# Moving a provider test to Janus

How a provider that verifies inside its test suite moves to Janus: pact-js's `Verifier` and
`MessageProviderPact`, pact-jvm's JUnit 5 provider runner, and pact_verifier's provider API in Rust
(S6.1a6d, [ADR 0132](decisions/0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md)).
Staged plan S1.15 built the first two integrations, and [ADR 0056](decisions/0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md)
decides them. A provider that verifies with the CLI has its own table:
[`verifier-migration.md`](verifier-migration.md). The pact gem's provider API (`http_pact_provider`) is staged
plan S6.1b6d's: until it is built, a Ruby provider verifies with the SDK's own `PactJanus::Verifier` or the CLI.

Each row is one of three things:

- **kept**: spelled and behaving as today.
- **adapted**: the same thing, spelled or done differently, as the row says.
- **dropped**: refused by name, with what to do instead.

Every **kept** row is a case of the SDK conformance suite: a test written as a user of the facade
writes one, under [`conformance/cases/facade/`](../conformance/cases/facade), which the SDK that ships the
facade runs in its build. The suite's lint reads the rows here, and fails a `kept` row no case names
([ADR 0076](decisions/0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md)).

pact-js's and pact-jvm's own provider examples run on these integrations in this repository's tests
(`sdks/typescript/test/examples`, `sdks/jvm/.../PactJvmExamplesTest.java`). Their pacts are
fixtures in [the verifier corpus](../corpora/verifier/README.md), where today's verifier and
`janus verify` reach the same verdicts, apart from the differences recorded below.

## pact-js

Change the import, and nothing else for most tests:

```ts
// before
import { Verifier } from "@pact-foundation/pact";
// after
import { Verifier } from "pact-janus/verifier";

await new Verifier({
  providerBaseUrl: "http://localhost:3001",
  pactUrls: [path.resolve("pacts/UserConsumer-UserProvider.json")],
  stateHandlers: {
    "a user with ID 1 exists": async () => seedUser({ id: 1, name: "Alice" }),
  },
}).verifyProvider();
```

`pact-janus/pact` exports the same names, beside pact-js's consumer API
([`consumer-test-migration.md`](consumer-test-migration.md)), so a suite with both sides changes
both imports to it. It runs under Jest and Vitest alike: it is a promise, and imports neither. As it runs, it prints the
run's report to standard output, as pact-js prints the verifier's: each interaction, its states and
whether it verified, then a summary. The engine writes it, so it reads as `janus verify`'s does
([ADR 0059](decisions/0059-the-engine-writes-a-verification-runs-report.md)). `require("pact-janus/verifier")`
works as `import` does, so a test suite written in CommonJS changes its `require` the same way. The
engine is the `janus-engine` executable that `JANUS_ENGINE` names, else the one the SDK was released
with, which it fetches on first use ([ADR 0060](decisions/0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md)).
The SDK itself is installed from its [release](https://github.com/rholshausen/pact-janus/releases),
as [`sdks/README.md`](../sdks/README.md#installing-a-release) says.
Underneath it is the SDK's
own `Verifier` (`import { Verifier } from "pact-janus"`), which takes the protocol's spellings directly.

| pact-js | Janus | Verdict |
|---|---|---|
| `new Verifier(options).verifyProvider()` | The same; resolves with the run's result, and rejects with `VerificationFailedError` naming each failed interaction | kept |
| `new MessageProviderPact(options).verify()` | The same | kept |
| `providerBaseUrl` | The HTTP transport's `base-url` | kept |
| `pactUrls` (files) | Read by the SDK and sent inline | kept |
| `pactUrls` (`http`/`https` URLs) | A `urls` source, fetched with the broker credentials below. Files and URLs together are refused: one kind of source per run | adapted |
| `pactBrokerUrl`, `provider` | A `broker` source. With `pactUrls` too, refused: one kind of source per run | adapted |
| `pactBrokerToken`, `pactBrokerUsername`, `pactBrokerPassword` | The source's `auth`. Nothing is read from `PACT_BROKER_*`: a test passes what it wants sent | adapted |
| `consumerVersionSelectors` | Passed as the broker reads them | kept |
| `consumerVersionTags` | A selector `{ tag, latest: true }` per tag, as today's verifier writes them | kept |
| `enablePending`, `includeWipPactsSince` | Asked for only with selectors, which is when today's verifier asks | kept |
| `providerVersionBranch`, `providerBranch` | The source's `provider-branch` and the published result's `branch` | kept |
| `providerVersionTags` | The source's `provider-tags` and the published result's `tags` | kept |
| `failIfNoPactsFound: false` | The source's `require-pacts: false` | kept |
| `publishVerificationResult`, `providerVersion`, `buildUrl` | The run's `publish` option. Publishing without `providerVersion` is refused | kept |
| `consumerFilters` | The run's `filter.consumers` | kept |
| `customProviderHeaders` | The HTTP transport's `headers`, as a map or as `"Name: value"` lines | kept |
| `disableSslVerification`, `validateSSL: false` | The HTTP transport's `client.tls.insecure` | kept |
| `stateHandlers` | A state handler per name, a function or `{ setup, teardown }`. What a setup returns is the provider-state values a `ProviderState` generator reads | kept |
| A state with no handler | The exchange runs with no setup, with a `state-unhandled` warning in the run's report, which the SDK prints on standard output ([ADR 0059](decisions/0059-the-engine-writes-a-verification-runs-report.md)), and on the result's `warnings`, as pact-js warns ([ADR 0058](decisions/0058-a-provider-state-no-hook-sets-up-is-a-warning-or-a-failure-by-choice.md)). The SDK's own `Verifier` with `options: { "unhandled-states": "fail" }` fails it instead | kept |
| `requestFilter` | An Express-style middleware `(req, res, next)`, called with the request's method, path, URL, headers, query and body. Only the headers it leaves on `req` reach the provider, because a filter must say what it changes before the run (lifecycle-hooks spec §4.3). A middleware that answers the request itself fails the exchange | adapted |
| `messageProviders` | A message producer per description. It receives today's request for the message: its description, provider states, and a synchronous message's request | kept |
| `providerWithMetadata(fn, metadata)` | The message's metadata. A `contentType` in it labels the body. A body with none is JSON, as pact-js's proxy writes it | kept |
| `beforeEach`, `afterEach` | Refused. They ran on the edges of today's state-change calls, and no hook point comes before a state's setup. Do the work in a state handler's setup or teardown | dropped |
| `providerStatesSetupUrl`, `providerStatesSetupTeardown`, `providerStatesSetupBody` | Refused. Use `stateHandlers`, or a `state-setup` hook in `verifier.janus.yaml` (the `config` option), written as [`janus verify -s`](verifier-migration.md) writes one | dropped |
| `transports` | Refused. A message transport is a `produce-message` hook in `verifier.janus.yaml` | dropped |
| `tlsClientOptions` | Not taken. Use the SDK's own `Verifier` with `transport: { client: { tls: { "client-certificate": … } } }` | dropped |
| `logLevel` | How much the engine logs on its standard error, as `LOG_LEVEL` sets it too; `RUST_LOG` overrides both ([ADR 0061](decisions/0061-the-engines-logs-are-the-runtimes-own-set-and-shown-by-its-logging-configuration.md)) | kept |
| `logFile` | Accepted, no effect. The engine logs to its standard error | dropped |
| `timeout` | Accepted, no effect. The test framework's own timeout bounds the test | dropped |
| `changeOrigin`, `proxyHost` | Accepted, no effect. They configured pact-js's proxy, and Janus has none: requests go to the provider directly | dropped |
| `config`, `components`, `engine` | Janus's own: a `verifier.janus.yaml`, declared components, and how the engine is reached | — |

## pact-jvm (JUnit 5)

The verification is one run, reported as one test per interaction as the engine verifies it. A
`@TestFactory` replaces the `@TestTemplate`, and the target is the verifier's provider URL:

```java
// before
@Provider("myAwesomeService")
@PactFolder("pacts")
class ContractTest {
  @TestTemplate
  @ExtendWith(PactVerificationInvocationContextProvider.class)
  void testTemplate(PactVerificationContext context, HttpRequest request) {
    request.addHeader("X-ContractTest", "true");
    context.verifyInteraction();
  }

  @BeforeEach
  void before(PactVerificationContext context) {
    context.setTarget(new HttpTestTarget("localhost", 8080));
  }

  @State("default")
  Map<String, Object> toDefaultState() { return Map.of("ticketId", "1234"); }
}

// after
class ContractTest {
  @RegisterExtension
  static final JanusProviderExtension janus = JanusProviderExtension.of(() -> Verifier
      .forProvider("http://localhost:8080")
      .withPacts(List.of(Path.of("pacts/contract.json")))
      .requestFilter(request -> {
        Map<String, Object> headers = new HashMap<>((Map<String, Object>) request.get("headers"));
        headers.put("X-ContractTest", List.of("true"));
        return Map.of("headers", headers);
      }));

  @TestFactory
  Stream<DynamicTest> testTemplate() {
    return janus.interactions(this);
  }

  @State("default")
  Map<String, Object> toDefaultState() { return Map.of("ticketId", "1234"); }
}
```

| pact-jvm | Janus | Verdict |
|---|---|---|
| `@TestTemplate` with `PactVerificationInvocationContextProvider`, `context.verifyInteraction()` | A `@TestFactory` returning `janus.interactions(this)`. It is one run, and each interaction result becomes a dynamic test as it arrives, named `<consumer>: <description>`, with the variant when it is not the base | adapted |
| A failed interaction | Its test fails with the result's mismatches, or its error | kept |
| A pending pact's failure | Its test is aborted: reported, and failing nothing | adapted |
| A filtered run | A last test, `verification`, is aborted: not every variant was verified (ADR 0041) | adapted |
| `@Provider` | Not needed: the pacts the verifier names are the ones verified. A broker source names its provider | adapted |
| `@PactFolder`, `@PactSource` of files | `withPacts`, naming each file | adapted |
| `@PactBroker`, `@PactBrokerAuth`, `@VersionSelector`, `pactbroker.*` properties | `withBroker`, as engine-protocol spec §8.3 spells a broker source. Nothing is read from system properties or the environment | adapted |
| `pact.verifier.publishResults`, `pact.provider.version`, `pact.provider.branch` | `withOptions(Map.of("publish", …))` | adapted |
| `@PactFilter`, `pact.filter.*` | `withOptions(Map.of("filter", …))`, as `janus verify`'s filters | adapted |
| `context.setTarget(new HttpTestTarget(host, port))` | `Verifier.forProvider(url)` | adapted |
| `HttpsTestTarget(…, insecure)` | `withTransport(Map.of("client", Map.of("tls", Map.of("insecure", true))))` | adapted |
| `MessageTestTarget` | Not needed: a message is asked of the `@ProvidesMessage` methods. The verifier still takes a provider URL, which a messages-only run never reaches | adapted |
| `@State(value, action)` | `io.pact.janus.sdk.State`, on the test class, its superclasses or its interfaces' default methods. A method takes no parameter or the state's parameters as a `Map`, and a setup may return a `Map` of provider-state values. `action = TEARDOWN` is the teardown | kept |
| `context.withStateHandlers(...)`, state classes | `Verifier.state(name, setup, teardown)` on the verifier the extension runs | adapted |
| A state with no `@State` method | The exchange runs with no setup and a `state-unhandled` warning, where pact-jvm fails the interaction ([ADR 0058](decisions/0058-a-provider-state-no-hook-sets-up-is-a-warning-or-a-failure-by-choice.md)). `withOptions(Map.of("unhandled-states", "fail"))` fails it as pact-jvm does | adapted |
| `@PactVerifyProvider(description)` | `@ProvidesMessage(description)`. A method takes no parameter or today's request for the message as a `Map`, which carries a synchronous message's request | kept |
| A `String`, `byte[]` or `MessageAndMetadata` returned | A `String`, `byte[]`, or `Message.of(bytes).withMetadata(map)`. Any other value is written as JSON | adapted |
| A message body with no content type | Read by the engine from its metadata's `contentType`, else from its octets. pact-jvm labels it with the type the pact expects. A JSON body reads as JSON either way | adapted |
| A request changed in the template (`request.addHeader`), `@TargetRequestFilter` | A request filter on the verifier: `requestFilter(request -> …)` receives the request's slots and returns the ones it changes, the headers by default | adapted |
| `@IgnoreNoPactsToVerify` | A broker source's `require-pacts: false` | adapted |
| pact-jvm's logs, through SLF4J | The engine's, through SLF4J too, to the logger `io.pact.janus.engine`, whose level is how much the engine logs: `logging.level.io.pact.janus.engine=debug` under Spring Boot ([ADR 0061](decisions/0061-the-engines-logs-are-the-runtimes-own-set-and-shown-by-its-logging-configuration.md)) | kept |

## pact_verifier (Rust)

Rename the dependency, and nothing else for most tests. The facade's crate is `pact_janus_verifier`, from
the Rust SDK's release, and its library is named `pact_verifier`, so a suite's `use pact_verifier::...`
stand ([ADR 0132](decisions/0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md)):

```toml
[dev-dependencies]
# before
pact_verifier = "1.5"
# after
pact_verifier = { package = "pact_janus_verifier", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

```rust
use pact_verifier::*;
use pact_verifier::callback_executors::HttpRequestProviderStateExecutor;

let provider = ProviderInfo {
  name: "UserProvider".to_string(),
  host: "127.0.0.1".to_string(),
  transports: vec![ProviderTransport { port: Some(8080), ..ProviderTransport::default() }],
  ..ProviderInfo::default()
};
let result = verify_provider_async(
  provider,
  vec![PactSource::File("pacts/UserConsumer-UserProvider.json".to_string())],
  FilterInfo::None,
  vec![],
  &VerificationOptions::<NullRequestFilterExecutor>::default(),
  None,
  &Arc::new(HttpRequestProviderStateExecutor::default()),
  None,
).await?;
assert!(result.result);
```

Its types are pact_verifier's, with their names, and what a verification does is the engine's: one run
of the Rust SDK's `Verifier`, which starts the engine (`JANUS_ENGINE`, else the one the SDK was released
with) and prints the run's report as it goes, as `janus verify` does. A state executor and a request
filter are served on the SDK's loopback endpoint, as its own handlers are. The facade depends on
`pact_models`, whose types its API is written in, and on neither `pact_matching` nor the plugin driver.
pact_verifier's own tests run on it (`sdks/rust/verifier/tests/tests.rs`), changed where they pinned its
broker client's requests, which are now the engine's.

| pact_verifier | Janus | Verdict |
|---|---|---|
| `verify_provider_async(provider, sources, filter, consumers, options, publish, executor, metrics)`, `verify_provider` | One run. `result` is whether the run verified, `interaction_results` each interaction's result, and `errors` each failure under its result's description (`pending_errors` when the broker said its pact is pending) | kept |
| `ProviderInfo`'s `host` and its HTTP `transports` entry, else its deprecated `protocol`, `port` and `path` | The HTTP transport's `base-url`, as `ProviderTransport::base_url` writes it | kept |
| A message interaction | Asked of the provider as today's verifier asks: POSTed to the `transports` entry the pact names for it, else to the HTTP base URL ([ADR 0046](decisions/0046-ask-a-provider-for-a-message-through-produce-message-and-let-the-transport-name-its-parts.md)). pact_verifier has no in-process producer, and nor does the facade: a test that would rather produce the message itself, with no HTTP endpoint, uses the Rust SDK's own `pact_janus::Verifier::message` and `ProducedMessage` ([ADR 0056](decisions/0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md)) | kept |
| `PactSource::File`, `PactSource::Dir`, `PactSource::String` | Read by the facade, a directory's `.json` files in name order, and sent inline | kept |
| `PactSource::BrokerWithDynamicConfiguration` | A `broker` source: its `selectors` as written, `enable_pending`, `include_wip_pacts_since`, `provider_branch`, `provider_tags` and `auth`. The engine POSTs to the pacts-for-verification link the index advertises, without GETting it first | kept |
| `PactSource::BrokerUrl` | A `broker` source with no selectors: the broker's default, each consumer's latest pact, from the pacts-for-verification endpoint rather than the latest-pacts one | adapted |
| `PactSource::URL`, `PactSource::WebhookCallbackUrl` | A `urls` source. Every URL is fetched with the same credentials, so URLs with different ones are verified in runs of their own | adapted |
| Sources of more than one kind: files, URLs and a broker, or two brokers | Refused, an `Err`: one kind of source per run, as the other facades refuse it | adapted |
| `PublishOptions` | The run's `publish` option, for pacts fetched from a broker or by URL; a pact read from a file is not published, as today. Without `provider_version`, an `Err`. The result is published by `Pact Janus` | kept |
| `consumers`, `FilterInfo::Description`, `FilterInfo::State`, `FilterInfo::DescriptionAndState` | The run's `filter`, as `janus verify`'s filters: a pattern found in the description or a state's name, an empty state pattern meaning no state. A filter that admits no interaction is refused, and a filtered run is not published ([ADR 0041](decisions/0041-refuse-a-filter-that-names-no-recorded-variant-and-report-a-narrowed-run-as-filtered.md)) | adapted |
| `FilterInfo::InteractionIds` | By description only, matched whole; an `InteractionId` or `InteractionKey` is refused, an `Err` | adapted |
| `custom_headers`, `request_timeout`, `disable_ssl_verification`, `follow_redirects` | The HTTP transport's `headers`, and the client options `timeouts.request-ms`, `tls.insecure` and `follow-redirects`. The timeout bounds each hook call too | kept |
| `no_pacts_is_error: false`, `broker_request_retries` | The broker source's `require-pacts: false`, and its client's `retries` | kept |
| `exit_on_first_failure` | The run's `stop-on-first-failure` | kept |
| `run_last_failed_only` | Refused, an `Err`: the engine keeps no record of a previous run. Filter the interactions instead | dropped |
| `coloured_output`, `metrics_data` | Accepted, no effect. The report is printed without colour, and no usage metrics are sent | dropped |
| `ProviderStateExecutor` | Called for each of an interaction's provider states at setup, with its parameters, and at teardown when `teardown()` says so; what it returns is the provider-state values a `ProviderState` generator reads, and an `Err` fails the interaction. It is not called for an interaction with no state, and its `interaction_id` and `client` are `None` | adapted |
| `HttpRequestProviderStateExecutor` | The state change requests are the engine's, as [`janus verify -s`](verifier-migration.md) sends them: a body or a query, teardown when asked, retried as `retries` says. With no URL, nothing is set up | kept |
| `RequestFilterExecutor` | A request filter, given the request's method, path, query and headers as an `HttpRequest`. What it returns of those reaches the provider; its body is not changed, and `call_non_http` is not called. A plugin transport's request is filtered with the SDK's own `Verifier` | adapted |
| A run that verifies nothing: a broker that refuses the request, or cannot be reached | `result: false`, with the engine's error in `errors` under `Failed to load pact`, the broker's own words included | kept |
| `VerificationInteractionResult` | The engine's result: `consumer`, `provider`, `interaction_description` (with the variant when it is not the base), `provider_states`, `description` (`Verifying a pact between … Given … - …`), `pending`, `duration`. `output` and `notices` are empty: the run's report is printed | adapted |
| `MismatchResult`, `VerificationMismatchResult`, `pact_matching::Mismatch` | `MismatchResult::Mismatches` carries the engine's mismatches, `pact_verifier::Mismatch`: where (`$.response.body.id`), what it says, and the action that found it. There is no `expected` and `actual` interaction | adapted |
| A V4 pact's pending interaction, read from a file | Verified as any other: pending is the broker's to decide ([ADR 0051](decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md)). `verify_pact_internal` still marks its result pending | adapted |
| `verify_pact_internal` | The pact written as its JSON and verified as a file is | adapted |
| `pact_broker`'s client functions, `provider_client`, `interaction_mismatch_output` | Not provided: the engine's broker client fetches and publishes, and the engine sends every request | dropped |

## Pacts that need a pact plugin

A pact that names a pact plugin (protobuf, gRPC, CSV, …) is verified through `janus-plugin-bridge`, as
`janus verify` verifies it ([verifier-migration.md](verifier-migration.md#pact-plugins)). Each engine
release carries the bridge as `janus-plugin-bridge-<triple>`. Download the one for your platform from
the release of the engine the SDK runs, and set `JANUS_PLUGIN_BRIDGE` to it where the tests run, or name
it in the test: `pluginBridge` in the TypeScript `Verifier`'s options, `withPluginBridge(path)` on the
JVM's. pact-js's and pact-jvm's provider APIs read `JANUS_PLUGIN_BRIDGE` too, so a test written with them
changes nothing
([ADR 0112](decisions/0112-release-janus-plugin-bridge-with-the-engine-and-let-a-verifier-find-it-where-it-is-named.md)).
The plugins are installed as today. Without a bridge, an interaction that needs a plugin is refused by
name and the rest of the pact is verified.

A gRPC provider that needs a token gets it from a request filter that declares the request's `metadata`,
where pact-jvm's test changed its `RequestData` parameter
([ADR 0114](decisions/0114-a-transport-may-prepare-the-request-hooks-see-and-a-send-may-answer-with-output.md)).
In TypeScript:

```ts
verifier.requestFilter(
  (request) => ({ ...request, metadata: { ...(request.metadata as object), authorization: token } }),
  { changes: ["metadata"] },
);
```

On the JVM it is `requestFilter(filter, List.of("metadata"))`. A pact with HTTP interactions too needs a
filter that declares `headers` and `metadata`, and changes the one the request it was given has. The
plugin's own account of each interaction is printed in the run's report.

## Differences from today's verdicts

- **A credential header in a Janus contract.** A contract records the `Authorization`, `Cookie` and
  `Proxy-Authorization` request headers as `"[redacted]"`, and a verifier sends what was recorded
  ([ADR 0074](decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)). A
  provider that checks them supplies its own with a request filter, as pact's advice has always been;
  a failed interaction names each redacted header no filter replaced. A pact verified as it stands is
  sent as it stands.

- **A `ProviderState` generator on the expected response.** pact-jvm generates the expected response
  from the provider-state values too, so a `Location` header recorded as `/users/666` with a
  generator from `${userId}` verifies against `/users/666554433`. Today's `pact_verifier_cli`, which
  pact-js uses, compares the recorded value and fails it, and Janus agrees with today's
  (`corpora/verifier/examples/pact-jvm/provider-state-injected`).
