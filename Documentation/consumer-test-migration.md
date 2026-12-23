# Moving a consumer test to Janus

How a consumer test written with pact-js, pact-jvm, pact_consumer or the pact gem moves to Janus. Staged plan S2.5a built
pact-js's, and
[ADR 0066](decisions/0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md)
decides how; S2.5c added pact-js's message consumer API to it. S2.5b built pact-jvm's, for its Java
DSL under JUnit 5, as
[ADR 0070](decisions/0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md)
decides. S6.1a6a built pact_consumer's, for its HTTP builders, as
[ADR 0129](decisions/0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)
decides. S6.1b6a built the pact gem's, for its HTTP tests, and S6.1b6b and S6.1b6c its messages and plugins, as
[ADR 0142](decisions/0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md) decides.
A provider test has its own note: [`provider-test-migration.md`](provider-test-migration.md).

Today's builders hand the engine the calls `pact_ffi` would make to build their interaction:
pact-js's and the pact gem's record the calls they make, and pact-jvm's and pact_consumer's, which call no FFI, build what
their library builds and submit it as those calls. The engine makes the calls itself, then converts the interaction they
build as `janus upgrade` converts a pact's
([contract-file spec §8](specs/contract-file/spec.md#8-converting-v1v4-pacts)). So a test
records the contract `janus upgrade` would write from the pact the library writes today, and
[S1.1's harness](../corpora/verifier/README.md) already holds those to the pact's verdicts. The test
runs once, against the interaction's example, as it does today. A test that wants variants (an
`optional` field shown both present and absent) moves to the Janus DSL.

One thing a recorded contract does differently from a pact: it never holds a credential
([ADR 0074](decisions/0074-redact-credentials-from-what-the-engine-records-and-reports.md)). An
`Authorization`, `Proxy-Authorization` or `Cookie` request header, or a `Set-Cookie` response
header, is recorded as `"[redacted]"`, and the contract lists it under `redacted`
([contract-file spec §5.6](specs/contract-file/spec.md#56-redacted-members)). The test itself runs as
before: the mock still matches the header the test declared. A provider then verifies with a token
of its own, through a request filter or `--header`, as pact's advice has always been. A test whose
provider accepts one fixed fake token keeps it: the Janus DSL's `redaction: { keep:
["request.headers.authorization"] }`, or `withKept` in the JVM SDK. `add` names other members to
redact, an `x-api-key` header or a body's `password`. The facades take no option: they redact the
defaults, as `janus upgrade` does.

Each row is one of three things, as ADR 0066 decision 5 decides them:

- **kept**: spelled and behaving as today. A matcher's rule converts with nothing lost.
- **adapted**: the same thing, done differently, as the row says. A matcher's rule converts with a
  judgement the row states.
- **dropped**: refused by name, or a matcher whose rule converts with something lost, with what to do
  instead.

Every **kept** row is a case of the SDK conformance suite: a test written as a user of the facade
writes one, under [`conformance/cases/facade/`](../conformance/cases/facade), which the SDK that ships the
facade runs in its build. The suite's lint reads the rows here, and fails a `kept` row no case names
Each case pins the contract its test recorded, read against the row, so a
rule that stops converting with nothing lost fails it ([ADR 0076](decisions/0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md)).

pact-js's own consumer examples run on its facade in this repository's tests
(`sdks/typescript/test/examples`), each beside its provider test. Each records what `janus upgrade`
makes of the pact pact-js wrote, and each provider verifies the contract its consumer test recorded.
pact-jvm's own JUnit 5 consumer tests run on its facade (`sdks/jvm/facade/src/test`), their imports
changed, and each contract they record is compared with what `janus upgrade` makes of the pact
pact-jvm 4.7.8 wrote running the same test.

## pact-js

Change the import, and nothing else for most tests:

```ts
// before
import { Matchers, Pact } from "@pact-foundation/pact";
// after
import { Matchers, Pact } from "pact-janus/pact";

const { like, integer, eachLike } = Matchers;

const provider = new Pact({ consumer: "UserConsumer", provider: "UserProvider", dir: "pacts" });

it("fetches a user by ID", () =>
  provider
    .addInteraction()
    .given("a user with ID 1 exists")
    .uponReceiving("a GET request for user 1")
    .withRequest("GET", "/users/1", (builder) => builder.headers({ Accept: "application/json" }))
    .willRespondWith(200, (builder) => {
      builder.headers({ "Content-Type": "application/json" });
      builder.jsonBody(like({ id: integer(1), name: like("Alice") }));
    })
    .executeTest(async (mockserver) => {
      const user = await new UserServiceClient(mockserver.url).getUser(1);
      expect(user.id).toBe(1);
    }));
```

`pact-janus/pact` exports pact-js's names: `Pact`, `PactV4`, `PactV3`, `Matchers` (`MatchersV3`),
`SpecificationVersion`, `XmlBuilder`, and the provider side's `Verifier`, `MessageProviderPact` and
`providerWithMetadata`, which `pact-janus/verifier` exports too. It runs under Jest and Vitest alike,
and `require("pact-janus/pact")` works as `import` does. Each `executeTest` starts the engine
(`JANUS_ENGINE`, else the one the SDK was released with) and ends it. When a conversion loses
something, the test prints the engine's finding as a warning, prefixed `pact-janus:`, unless
`logLevel` is `error`.

A `Content-Type` the test wrote without a matcher is compared as a media type, as pact-js compared it:
a provider, or a consumer's client, that adds `; charset=utf-8` passes (S2.16, [ADR
0071](decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md)).
The contract says so with the HTTP component's `http:media-type`. Any other header the test wrote
without a matcher is compared as written.

### The builders and their options

| pact-js | Janus | Verdict |
|---|---|---|
| `new Pact(options)`, `new PactV4(options)`, `new PactV3(options)` | The same | kept |
| `consumer`, `provider` | The contract's consumer and provider | kept |
| `dir` | Where the contract is written, as `<consumer>-<provider>.janus.json`: a Janus contract, not a pact. Default `./pacts`. Test files recording one pair merge into one file, as pact-js's do ([ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)). A run should clear the directory first | adapted |
| `spec` | The pact version the calls build to. From V3, a binary body gets a content-type rule, as pact-js's does | kept |
| `logLevel` | How much the engine logs, as `LOG_LEVEL` sets it too; `RUST_LOG` overrides both | kept |
| `host`, `port` | The mock's address | kept |
| `tls: true` | Refused: the mock serves plain HTTP | dropped |
| `cors` | Accepted, no effect. The mock answers no CORS preflight, which only a browser sends | dropped |
| `addInteraction()` … `.executeTest(fn)` | The same. The test runs once, against the interaction's example, and `executeTest` resolves with what it returned | kept |
| A test that throws | Its error is rethrown, what the mock found is printed beside it, and no contract is written | kept |
| A request that was missing or did not match | `executeTest` rejects, "Test failed for the following reasons", naming the interaction or each mismatch, and no contract is written | kept |
| `given(state, params?)`, `uponReceiving(description)` | The same | kept |
| `withRequest(method, path, builder)`: `query`, `headers`, `jsonBody`, `xmlBody`, `binaryFile`, `body`, `matchingRules` | The same calls | kept |
| `multipartBody(contentType, file, part, boundary?)`, and `PactV3`'s `withRequestMultipartFileUpload`, `withResponseMultipartFileUpload` | The same calls, but the same bytes on every run: with no boundary the engine derives one from the part rather than drawing one at random. The part's `Content-Type` is the one given, where pact-js guessed one from the file's extension. Each part's body is a `content-type` of the type given, matched against the part's own `Content-Type` ([ADR 0077](decisions/0077-match-a-multipart-parts-content-type-against-its-own-label.md)) | adapted |
| `willRespondWith(status, builder)`, with `matchStatus(…)` as the status | The same | kept |
| `addGraphQLInteraction()`: `withOperation`, `withVariables`, `withRequest`, `withQuery`, `withMutation` | The same, the query a whitespace-tolerant pattern as pact-js writes it. A query is not parsed: an invalid one is not refused at the call. A parsed document is read from its source text (`loc.source.body`, which `gql` sets) | adapted |
| `pending()` | Accepted, no effect: a contract has no pending interactions, and the broker decides ([ADR 0051](decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md)) | dropped |
| `comment()`, `testName()`, `reference()` | Accepted, no effect: a contract records none of them | dropped |
| `withCompleteRequest()` | Throws, as pact-js's does | kept |
| `usingPlugin()`, with `pluginContents` on an HTTP interaction's builders, and `expectsToReceive(description)` and `withPluginContents` on a message | The same calls, made through `janus-plugin-bridge`, which `pluginBridge` or else `JANUS_PLUGIN_BRIDGE` names. Without it, `executeTest` rejects, naming the plugin. Contents the plugin refuses also fail the test, with the plugin's message, where pact-js ignored the error and carried on. A session uses one version of each plugin. The contract names the plugin, and is verified through the same bridge ([ADR 0115](decisions/0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md), [ADR 0116](decisions/0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)) | adapted |
| `startTransport(transport, address, config?)`, then `executeTest((tc, message) => …)` | The same: the test runs against the plugin's own mock, through `janus-plugin-bridge`. The mock serves every message added since the last `executeTest`, and what it finds fails the whole test. `config` has no effect, as in pact-js, which never passes it to the plugin. An error the plugin reports, such as a method that was never called, is in the failure, where pact-js leaves it out. A transport that no plugin used by the message provides is refused by name, where pact-js ran the test with no mock and then failed with "Error in native callback". HTTP interactions added to the same `Pact` are not recorded by the message's test. Whether a test that never calls the mock fails is up to the plugin, as today: the protobuf plugin's fails, and the MATT plugin's passes ([ADR 0117](decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)) | adapted |
| `PactV3`: `given`, `uponReceiving`, `withRequest`, `willRespondWith`, `addInteraction`, `withRequestBinaryFile`, `withResponseBinaryFile`, `withRequestMatchingRules`, `withResponseMatchingRules`, `executeTest` | The same calls, in pact-js's order | kept |
| Several interactions before one `executeTest`, or one interaction called twice | The same: `PactV3`'s `executeTest` serves every interaction added since the last, and `Pact`'s every one added since its last `executeTest`, each as often as the test calls it ([ADR 0069](decisions/0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md)). A request two interactions match goes to the more specific | kept |
| `addAsynchronousInteraction()`: `given`, `expectsToReceive(description, builder)`, `withJSONContent`, `withMetadata`, `withMatchingRules`, `executeTest` | The same calls. `executeTest`'s function is handed the message, `{ contents: { content }, metadata }`, its JSON contents as their document and any other as text, and no mock is started ([ADR 0067](decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)) | kept |
| A message's `contentType` metadata | Compared as a media type, as pact-js compared it (ADR 0071). A message that names none has its contents' type checked as today's verifier checks it | kept |
| `withContent(contentType, buffer)` on a message, `MessageConsumerPact`'s `withBinaryContent` | The same calls: the test is handed the octets, as a `Buffer` | kept |
| `addSynchronousInteraction(description)`: `given`, `withRequest(builder)`, `withResponse(builder)`, `withJSONContent`, `withContent`, `withMatchingRules`, `executeTest` | The same calls. `executeTest`'s function is handed `{ Request: { content }, Response: [{ content }] }`, each a `Buffer`, with each generator's fresh value, where pact-js handed the contents as written | adapted |
| A synchronous message's response `withMetadata` | Accepted, no effect, as pact-js's: `pact_ffi` writes no synchronous message's metadata | kept |
| A synchronous message with several responses | The contract keeps the first, reported as `responses-dropped`, since today's verifier fails a message expecting more than one | dropped |
| `MessageConsumerPact`: `given`, `expectsToReceive`, `withContent`, `withTextContent`, `withMetadata`, `verify(handler)` | The same calls, a V3 message pact's unless `spec` says otherwise. The handler is handed `{ description, providerStates, contents, metadata }`, and the contract is written when it resolves. `pactfileWriteMode` is accepted: contracts are always merged ([ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)) | kept |
| `MessageConsumerPact.json()` | Not provided: it returned pact-js's own state | dropped |
| `synchronousBodyHandler`, `asynchronousBodyHandler`, `v4SynchronousBodyHandler`, `v4AsynchronousBodyHandler` | The same | kept |
| `PactV2`, `MatchersV2` | Not provided: they are pact-js's older API. Move to `PactV3` or `Pact` first | dropped |

### The matchers

Each matcher returns the data pact-js's returns, so `reify`, `extractPayload` and `isMatcher` work as
they do. Its verdict is what the conversion does with the rule it writes.

| pact-js | The contract | Verdict |
|---|---|---|
| `like(v)` on a value, `string`, `boolean` | `type` | kept |
| `like(v)` on an object | The object written out, `type` at each position the rule reaches, a nested list an `each-like` of its first element with `min: 0` | kept |
| `like(v)` on a list | `each-like` of its first element with `min: 1`, where pact-js admitted an empty list. Use `atLeastLike(v, 0)` if an empty list is a case the consumer handles. A list whose elements differ, `like(['red', 1])`, is an `array` of that length, by position ([ADR 0135](decisions/0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md)) | adapted |
| `eachLike(v, min)`, `atLeastOneLike`, `atLeastLike`, `constrainedArrayLike` | `each-like` with `min`, and `max` where given | kept |
| `atMostLike(v, max)` | `each-like` with `min: 0` and `max` | kept |
| `integer`, `decimal`, `number` | The kind. With no example, a random value on every reply, as pact-js's mock serves one | kept |
| `regex`, `email`, `ipv4Address`, `ipv6Address`, `iso8601Date`, `iso8601DateTime`, `iso8601DateTimeWithMillis`, `iso8601Time`, `rfc1123Timestamp`, `hexadecimal`, `uuid` | `regex`, anchored, since pact-js's patterns match the whole value (S1.18) | kept |
| `datetime`, `timestamp`, `date`, `time` | `datetime`, `date`, `time`, with the format | kept |
| `includes`, `nullValue`, `equal`, `contentType` | `include`, `null`, `equality`, `content-type` | kept |
| `eachKeyLike`, `eachValueMatches` | `each-entry` | kept |
| `eachKeyMatches(example, rules)` | `each-entry` with the keys held to the rules and the values open: pact-js also compared each member the example names, which `each-entry` cannot say. Nothing checks the values yet | dropped |
| `arrayContaining(…)` | `contains`, which needs a distinct element for each variant, where pact-js let one element satisfy two | adapted |
| `matchStatus(status, class or list)` | `http:status-class` | kept |
| `fromProviderState(expression, example)` | `type`, with a `ProviderState` generator a verifier fills from the state's values | kept |
| `url`, `url2` | `regex`, as pact-js's. The mock serves the example URL, not its own address, since no generator writes the mock's URL yet. A `RegExp` fragment is refused, since pact-js generated its example with `randexp`: pass `regex(pattern, example)` | dropped |
| `matchingRules(rules)` and PactV3's `with*MatchingRules` | Converted as a pact's rules at those paths are | kept |
| `reify`, `extractPayload`, `isMatcher` | The same | kept |

## pact-jvm (JUnit 5)

Add `io.pact.janus:janus-facade` beside `janus-sdk`, from the same release (ADR 0060), and replace
`au.com.dius.pact.` with `io.pact.janus.facade.` in the suite's imports. Nothing else changes for a
test written in the Java DSL:

```java
// before
import au.com.dius.pact.consumer.MockServer;
import au.com.dius.pact.consumer.dsl.PactDslJsonBody;
import au.com.dius.pact.consumer.dsl.PactDslWithProvider;
import au.com.dius.pact.consumer.junit5.PactConsumerTestExt;
import au.com.dius.pact.consumer.junit5.PactTestFor;
import au.com.dius.pact.core.model.RequestResponsePact;
import au.com.dius.pact.core.model.annotations.Pact;
// after
import io.pact.janus.facade.consumer.MockServer;
import io.pact.janus.facade.consumer.dsl.PactDslJsonBody;
import io.pact.janus.facade.consumer.dsl.PactDslWithProvider;
import io.pact.janus.facade.consumer.junit5.PactConsumerTestExt;
import io.pact.janus.facade.consumer.junit5.PactTestFor;
import io.pact.janus.facade.core.model.RequestResponsePact;
import io.pact.janus.facade.core.model.annotations.Pact;

@ExtendWith(PactConsumerTestExt.class)
@PactTestFor(providerName = "UserProvider")
class UserClientTest {
  @Pact(consumer = "UserConsumer")
  RequestResponsePact aUser(PactDslWithProvider builder) {
    return builder
        .given("a user with ID 1 exists")
        .uponReceiving("a GET request for user 1")
        .path("/users/1")
        .method("GET")
        .willRespondWith()
        .status(200)
        .body(new PactDslJsonBody().integerType("id", 1).stringType("name", "Alice"))
        .toPact();
  }

  @Test
  void fetchesAUser(MockServer mockServer) throws IOException {
    User user = new UserServiceClient(mockServer.getUrl()).getUser(1);
    assertEquals(1, user.id());
  }
}
```

The facade's classes are pact-jvm's Java DSL, ported with their names (ADR 0070 decision 4): each
builds the example, rules and generators pact-jvm's builds, and the facade depends on nothing of
pact-jvm's. Each test starts the engine (`JANUS_ENGINE`, else the one the SDK was released with)
and ends it. When a conversion loses something, the test prints the engine's finding to stderr,
prefixed `pact-janus:` and naming the interaction.

A `Content-Type` the test wrote without a matcher is compared as a media type, as pact-jvm compared
it: the same type, in any case, with each parameter it names, and others allowed. So a client's
`application/json; charset=UTF-8` meets a pact's `application/json`, and a client's `application/json`
does not meet the `application/json; charset=UTF-8` pact-jvm's builders write for a JSON body, in
pact-jvm's mock or the facade's (S2.16,
[ADR 0071](decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md)).
Any other header the test wrote without a matcher is compared as written.

### The extension and its annotations

| pact-jvm | Janus | Verdict |
|---|---|---|
| `@ExtendWith(PactConsumerTestExt.class)`, `@PactConsumerTest` | The same | kept |
| `@Pact(consumer, provider)` on a method taking `PactDslWithProvider` or `MessagePactBuilder`, returning `RequestResponsePact`, `MessagePact` or `V4Pact` | The same | kept |
| A `@Pact` method taking pact-jvm's V4 `PactBuilder` | The same, for the calls in the plugins section below. Its `expectsToReceiveHttpInteraction`, `expectsToReceiveMessageInteraction` and `expectsToReceiveSynchronousMessageInteraction` are not provided yet: they are staged plan S2.5d | adapted |
| A `@Pact` method taking `SynchronousMessagePactBuilder` | Refused by name: that builder is staged plan S2.5d | dropped |
| `@PactTestFor(providerName, pactMethod, pactMethods, pactVersion, providerType)`, on the class or the method | The same. `pactVersion` is the pact version the builders build to, V4 unless named | kept |
| `@PactTestFor(hostInterface, port)`, `@MockServerConfig(hostInterface, port, providerName)`, `@MockServers` | The mock's address, `${name}` read from a system property, else the environment, as pact-jvm reads it. An IPv6 mock's URL has its brackets | kept |
| Several providers in one test: `pactMethods` naming each provider's methods, `@ForProvider` on each parameter | The same: one mock for each provider, each recording its own contract | kept |
| `@PactTestFor(https = true)`, its `keyStore*` options, `@MockServerConfig(tls, keyStore*)` | Refused by name: the mock serves plain HTTP | dropped |
| `@PactTestFor(mockServerImplementation)`, `@MockServerConfig(implementation)` | Refused by name, but for `@MockServerConfig(implementation = Plugin)`, below: the engine runs its own mock | dropped |
| The injected `MockServer` | `getUrl()` and `getPort()`. The members pact-jvm's extension calls itself, such as `validateMockServerState`, are not provided | adapted |
| The injected `RequestResponsePact` or `V4Pact` | The same | kept |
| A message test's `List<Message>` (a V4 pact's `List<V4Interaction.AsynchronousMessage>`), `MessagePact` or `V4Pact` | The same: each message as its builder built it, its metadata keeping its values' own types. No mock is started ([ADR 0067](decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)) | kept |
| The test runs once, against each interaction's example | The same. Every interaction of the test's pact is served, each as often as the test calls it, and a request two interactions match goes to the more specific ([ADR 0069](decisions/0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md)) | kept |
| A request that did not match, or an interaction never called | The test fails with pact-jvm's message, "The following mismatched requests occurred" or "The following requests were not received", and no contract is written | kept |
| A test that throws | Its error is the test's failure, what the mock found is printed beside it, and no contract is written ([ADR 0064](decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md)) | kept |
| `@Pact` methods no test ran | The class fails, naming them, unless the method or its test is `@Disabled` | kept |
| `@PactIgnore` | The same: the extension leaves the test alone | kept |
| `@PactDirectory`, `pact.rootDir`, else `build/pacts` under Gradle and `target/pacts` otherwise | Where the contract is written, as `<consumer>-<provider>.janus.json`: a Janus contract, not a pact. Test classes recording one pair merge into one file, as pact-jvm's do, and an interaction recorded two ways is a `contract-conflict` ([ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)). `pact.writer.overwrite` is not read. A run should clear the directory first | adapted |
| JUnit 4: `PactProviderRule`, `PactProviderRuleMk2`, `@PactVerification`, `ConsumerPactTest` | Not provided: JUnit 4 is not supported (S2.4). Move the test to JUnit 5's `PactConsumerTestExt` first | dropped |
| `ConsumerPactRunnerKt.runConsumerTest` | Not provided: run the test under `PactConsumerTestExt` | dropped |

### Plugins

A plugin's test runs through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE` names. Without it, the
test fails, naming the plugin. pact-plugins' CSV and gRPC consumer tests run on the facade
(`sdks/jvm/plugin-tests`) with only their imports changed. Each contract they record is what
`janus upgrade` makes of the pact pact-jvm writes
([ADR 0118](decisions/0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md)).

| pact-jvm | Janus | Verdict |
|---|---|---|
| `PactBuilder.usingPlugin(name)`, `usingPlugin(name, version)` | The same. With no version, the newest installed is used, and the contract records which it was, so name a version when several machines record one contract. The plugin is loaded after the `@Pact` method has run, so one that cannot be loaded fails the test then | adapted |
| `expectsToReceive(description, type)`, and with a key | The same types, found by any trailing part of their name, such as `core/interaction/synchronous-message` or `http`. A type that is not found is refused by name. The key has no effect | adapted |
| `with(Map)`, `with(PluginInteractionBuilder)` | The same. The plugin is asked after the `@Pact` method has run, so contents it refuses fail the test then, with its message. Each request and response body is compared with its own configuration. A body given as a `DslPart` keeps its own rules. Other HTTP properties are `request.method`, `path`, `query` and `headers`, and `response.status` and `headers` | adapted |
| `request.headers` or `response.headers` given with contents | They replace every header, as pact-jvm's do, the contents' `Content-Type` included. The body's type is then compared with the one the client sends, parameters included, as today's Rust mock and verifier compare it. pact-jvm compares only the types, so name the `Content-Type` among the headers if the client leaves out a parameter | adapted |
| `given`, `toPact`, `usingLegacyDsl`, `usingLegacyMessageDsl`, `filePath`, `textFile` | The same. `comment` and `addMetadataValue` are accepted and have no effect | adapted |
| `@MockServerConfig(implementation = Plugin, registryEntry)`, with `hostInterface`, `port` and `transportConfig` | The test runs against the plugin's own mock, which serves every interaction of the provider's pact. The last part of `registryEntry` names the transport. An HTTP interaction in that pact is refused by name, where pact-jvm wrote it untested over the plugin's transport | adapted |
| What a plugin's mock finds | It fails the test, and no contract is written. pact-jvm reads only what the plugin says as its mock is shut down, so it passes a mismatch the MATT plugin found, and writes its pact. Whether a test that never calls the mock fails is up to the plugin, as today ([ADR 0117](decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)) | adapted |
| An injected `V4Interaction.SynchronousMessages` or `V4Interaction.AsynchronousMessage`, a `List`, or a `V4Pact` | The message the plugin configured: its octets, its type and its metadata. Its rules and generators are the engine's, and are not given. With no mock, the plugin's generated values are filled in, where pact-jvm gave them as written. A synchronous message has its first response | adapted |
| An injected `V4Interaction.SynchronousHttp` | Not injected. A `V4Pact` holds one, with no contents, because the engine sets them up | dropped |

### The builders

| pact-jvm | Janus | Verdict |
|---|---|---|
| `ConsumerPactBuilder.consumer(name).hasPactWith(provider)`, `pactSpecVersion` | The same | kept |
| `given(state)`, `given(state, params)`, several states | The same | kept |
| `uponReceiving`, `path`, `method`, `query`, `encodedQuery`, `headers`, `setDefaultRequestValues`, `setDefaultResponseValues` | The same | kept |
| `matchPath`, `matchHeader`, `matchQuery`, `queryMatchingDate`, `queryMatchingTime`, `queryMatchingDatetime` and their ISO forms, given an example | `regex`, anchored, and the date and time rules with their format | kept |
| The same with no example, and `stringMatcher(name, regex)` with none | The example is drawn from the pattern as pact-jvm draws it, but seeded by the pattern, so every run records the same example where pact-jvm drew a new one (ADR 0070 decision 3) | adapted |
| `body(...)`: a `DslPart`, a `String` with a content type or without, an XML `Document`; `bodyWithSingleQuotes` | The same. A body no generator fills is served as the octets pact-jvm wrote, so a test comparing its text sees pact-jvm's | kept |
| `body(JSONObject)`, `withContent(JSONObject)`, and a content type given as HttpCore's `ContentType` | Not taken: the facade depends on neither org.json nor HttpCore. Pass the object's `toString()`, and the content type as a `String` | dropped |
| `body(FormPostBuilder)` | A form body, its rules and generators by parameter ([ADR 0038](decisions/0038-read-form-bodies-as-a-query-string-through-a-built-in-form-component.md)) | kept |
| `body(PactXmlBuilder)` | An XML body, with its attributes, `eachLike` and namespaces ([ADR 0039](decisions/0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md)) | kept |
| `withBinaryData(bytes, contentType)` | The same: served and recorded as octets | kept |
| `withFileUpload(partName, fileName, contentType, bytes)` | The same, but with a boundary derived from the part rather than drawn at random, so a test records the same bytes on every run | adapted |
| `bodyMatchingContentType(contentType, example)` | `content-type`: the type the body is labelled as, or detected as when its label is `application/octet-stream` or missing ([ADR 0146](decisions/0146-detect-a-contracts-content-type-beyond-json-and-read-octet-stream-as-no-type.md)). Over a JSON example the rule is pact-jvm's at `$`, which reaches each value, as a v1–v4 rule at `$` does | kept |
| `headerFromProviderState`, `pathFromProviderState`, `queryParameterFromProviderState` | The example, with a `ProviderState` generator a verifier fills from the state's values | kept |
| `willRespondWith()`: `status`, `headers`, `matchHeader`, `matchSetCookie`, `body` and the rest as for the request | The same | kept |
| `successStatus()`, `clientErrorStatus()`, `serverErrorStatus()`, `nonErrorStatus()`, `errorStatus()`, `informationStatus()`, `redirectStatus()`, `statusCodes(list)` | `http:status-class` | kept |
| Several interactions in one pact, chained by `given` or `uponReceiving` after `willRespondWith` | The same | kept |
| `comment()`, `addMetadataValue()` | Accepted, no effect: a contract records neither | dropped |
| `MessagePactBuilder`: `consumer`, `hasPactWith`, `given`, `expectsToReceive`, `withContent` (a `DslPart`, a `PactXmlBuilder`, or a `String` with a content type), `withMetadata` (a `Map` or a `MetadataBuilder`) | The same calls, a V3 message pact's unless `pactVersion` says otherwise | kept |
| A message's `contentType` metadata | Compared as a media type, as pact-jvm compared it (ADR 0071) | kept |
| `PactDslJsonBody.pluginValue()` | Not provided: Janus cannot load pact plugins (ADR 0045) | dropped |
| pact-jvm's V4 `PactBuilder`, `MultipartBuilder`, and its Groovy, Spock and Kotlin DSLs | Not yet: staged plan S2.5d | dropped |

### The matchers

`PactDslJsonBody`, `PactDslJsonArray`, `PactDslJsonRootValue`, `PactDslRootValue`, the `LambdaDsl`
over them and `MetadataBuilder` write pact-jvm's rules and generators. A row's verdict is what the
conversion does with them.

| pact-jvm | The contract | Verdict |
|---|---|---|
| `stringType`, `like`, `numberType`, `booleanType`, and their plural forms | `type`, or `number` and `boolean` | kept |
| `integerType`, `decimalType` | `integer` and `decimal`, a number's kind read from how it is written, as pact-jvm reads it ([ADR 0072](decisions/0072-read-a-numbers-kind-from-how-it-is-written.md)) | kept |
| Any of these with no example | pact-jvm's fixed example, as `100` for `integerType`, with its random generator, which the mock fills fresh on every reply ([ADR 0048](decisions/0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md)) | kept |
| `stringValue`, `numberValue`, `booleanValue`, `equalTo`, and a member with no rule | `equality` | kept |
| `stringMatcher`, `uuid`, `hexValue`, `ipAddress` | `regex`, anchored, since pact-jvm's patterns match the whole value (S1.18) | kept |
| `integerMatching`, `decimalMatching`, `numberMatching` | The number's kind and the anchored `regex`, both held | kept |
| `date`, `time`, `datetime`, `timestamp`, `localDate`, and `dateExpression`, `timeExpression`, `datetimeExpression` | `date`, `time`, `datetime`, with the format. Generators, an expression's too, are filled as pact-jvm fills them | kept |
| `includesStr`, `nullValue` | `include`, and an `equality` with `null`: pact-jvm writes no rule for a null | kept |
| `valueFromProviderState` | `type`, with a `ProviderState` generator a verifier fills from the state's values | kept |
| `eachLike`, `minArrayLike`, `maxArrayLike`, `minMaxArrayLike`, `eachArrayLike` and its bounded forms | `each-like`, with `min` and `max` where given. `eachLike` and `eachArrayLike` name no length, and admit an empty list as pact-jvm's do: `min: 0` ([ADR 0079](decisions/0079-keep-each-likes-minimum-at-one-and-exercise-a-list-that-may-be-empty-with-an-element-first.md)) | kept |
| `array()` with no rule | An exact `array`, as pact-jvm compared it | kept |
| `arrayContaining(…)` | `contains`, which needs a distinct element for each variant, where pact-jvm let one element satisfy two | adapted |
| `eachKeyLike`, `eachValueLike`, `eachKeyMappedToAnArrayLike` | `each-entry` | kept |
| `eachValueMatching` | The example's entry, with the rules under its `*` path: pact-jvm and today's verifier apply them to the keys the example names, and allow others | kept |
| `eachKeyMatching(matcher)` | `each-entry` with the keys held to the rule and the values open: pact-jvm also compared each member the example names, which `each-entry` cannot say | dropped |
| `and(name, value, matchers…)` whose rules one subsumes, as a `regex` does a string's `type` | That rule, which admits only what all of them do | kept |
| `and(name, value, matchers…)` whose rules none subsumes | Its first rule, reported `rule-unmapped`: a shape has one operator, and none says what both do ([contract-file spec §8.2](specs/contract-file/spec.md#82-matching-rules-become-shapes)). Write the one rule that says it all, or check the rest in the test | dropped |
| `or(name, value, matchers…)` | The first rule alone, reported as `rule-combination-or`: a shape has no union of rules yet | dropped |
| `unorderedArray`, `unorderedMinArray`, `unorderedMaxArray`, `unorderedMinMaxArray` and their `newUnordered…` forms | `pact:ignore-order`, an operator nothing provides, reported as `rule-unmapped`. Today's Rust verifier fails pact-jvm's `ignore-order` rule as a plugin it does not have, so the contract fails it by name too: the mock refuses a request that uses it, and a provider's verification fails a response that does ([ADR 0073](decisions/0073-name-a-rule-nobody-implements-as-the-pact-components-operator-and-fail-by-it.md)). Rewrite it with `eachLike`, or `arrayContaining` if each element must be there | dropped |
| `matchUrl`, `matchUrl2` | `regex`, as pact-jvm's. The mock serves the example URL, not its own address, since no generator writes the mock's URL yet: the finding says so | dropped |
| `PactDslRootValue` (a text body) under a text `Content-Type`, `PactDslJsonRootValue` (a JSON value at the root) | The same rules at the root | kept |
| `PactDslRootValue` with no `Content-Type` | pact-jvm labels the text JSON, which it is not, so the contract asserts nothing about it (`body-not-parsed`). Name its type with `headers` | dropped |

## pact_consumer (Rust)

Rename the dependency, and nothing else for a test written with pact_consumer's builders. The facade's
crate is `pact_janus_consumer`, from the Rust SDK's release, and its library is named `pact_consumer`,
so a suite's `use pact_consumer::...` stand
([ADR 0129](decisions/0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md)):

```toml
[dev-dependencies]
# before
pact_consumer = "1.4"
# after
pact_consumer = { package = "pact_janus_consumer", git = "https://github.com/rholshausen/pact-janus", tag = "rust-sdk/v<version>" }
```

```rust
use pact_consumer::prelude::*;
use pact_consumer::*;

#[test]
fn fetches_a_user() {
  let service = PactBuilder::new("UserConsumer", "UserProvider")
    .interaction("a GET request for user 1", "", |mut i| {
      i.given("a user with ID 1 exists");
      i.request.path("/users/1").header("Accept", "application/json");
      i.response
        .ok()
        .content_type("application/json")
        .json_body(json_pattern!({ "id": like!(1), "name": like!("Alice") }));
      i
    })
    .start_mock_server(None, None);
  let user = UserServiceClient::new(service.url()).get_user(1).unwrap();
  assert_eq!(user.id, 1);
}
```

The builders and patterns are pact_consumer's, ported with their names, and build the `pact_models` pact
pact_consumer's build: the facade depends on `pact_models`, whose types its API is written in, and on
none of `pact_matching`, `pact_mock_server` or the plugin driver. Each mock server starts the engine
(`JANUS_ENGINE`, else the one the SDK was released with) and ends it as it is dropped. When a conversion
loses something, the test prints the engine's finding to stderr, prefixed `pact-janus:` and naming the
interaction. `PactBuilder::new` installs rustls' `ring` provider when none is, as pact_consumer's does,
for a test's own client. pact_consumer's own HTTP tests run on the facade
(`sdks/rust/consumer/tests/tests.rs`), with only what reads the written pact back changed to read the
contract.

A plugin is loaded by the engine, through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE` names, and
sets up the contents a builder was given as pact_consumer's builders have it set them up ([ADR 0131](decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)).
pact-plugins' Rust consumer examples run on the facade (`sdks/rust/plugin-tests`), and each contract is
what `janus upgrade` writes from the pact pact_consumer wrote.

A `Content-Type` the test wrote without a pattern is compared as a media type, as pact_consumer's mock
compared it (S2.16, [ADR 0071](decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md)).
Any other header the test wrote without a pattern is compared as written. A body given a type by `body2`
or `body_matching` and no `Content-Type` header has its type checked against the header the request
or response carries, as the pact's reader checks it
([ADR 0047](decisions/0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)).

### The builders

| pact_consumer | Janus | Verdict |
|---|---|---|
| `PactBuilder::new`, `PactBuilder::new_v4`, `PactBuilderAsync::new`, `PactBuilderAsync::new_v4` | The same: a V3 pact, or a V4 one, each interaction converted as `janus upgrade` converts that pact's | kept |
| `interaction(description, type, builder)`, with an async builder on `PactBuilderAsync`, and `push_interaction` | The same. The interaction's type has no effect, as in pact_consumer | kept |
| `build()` | The same: the `pact_models` pact the builders built | kept |
| `given(state)`, `given_with_params(state, params)`, several states | The same | kept |
| `comment`, `test_name`, `reference`, `with_key`, `pending`, `transport` | Accepted, no effect: a contract records none of them, and whether a pact is pending is a broker's to say ([ADR 0051](decisions/0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md)) | dropped |
| `method`, `get`, `post`, `put`, `delete`, `path`, `query_param`, each given a value or a pattern | The same. A pattern's rule is the path's or the parameter's | kept |
| `header`, `content_type`, `html`, `json_utf8`, each given a value or a pattern | The same. A header's pattern holds each of its values, and `json_utf8` is pact_consumer's `regex` | kept |
| `status`, `ok`, `created`, `no_content`, `unauthorized`, `forbidden`, `not_found` | The same | kept |
| `body`, `body2`, `json_body`, `body_matching`, `body_matching2` | The same. A body is served as the octets the test wrote, and a pattern's rules are the body's | kept |
| `path_from_provider_state`, `header_from_provider_state`, `body_generator` | The example, with the generator a verifier fills from the state's values, or the one named, which the mock fills fresh | kept |
| `contents(content_type, definition)` | When the pact names a plugin, the engine sets the contents up as pact_consumer does: the plugin's, when one claims the type, with the type the test named as the `Content-Type`. Otherwise a string, or an object's `contents`, is the body. `build()` has the contents no plugin set up, so a test that reads a plugin's body back from it fails ([ADR 0131](decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)) | adapted |
| `using_plugin`, `contents_for_plugin`, `PluginInteractionBuilder`, `PluginRule`, `plugin_rule` | The same, through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE` names. The engine loads the plugin when the mock starts or the messages are served, so one it cannot load fails the test then, and with no version the newest installed. A field's `plugin_rule` and `Generator::Plugin` are its plugin's, and `build()` names no plugin for them: name it with `using_plugin`, as pact-plugins' example does | adapted |

### The mock server

| pact_consumer | Janus | Verdict |
|---|---|---|
| `start_mock_server(None, config)` on a `PactBuilder`, a `PactBuilderAsync` or a `RequestResponsePact`, and `start_mock_server_async` | The same: one engine session for the pact, serving every interaction each time the test calls it, and a request two interactions match goes to the more specific ([ADR 0069](decisions/0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md)) | kept |
| `url()`, `path(path)` | The same | kept |
| A request that did not match, or an interaction never called | Dropping the mock server panics, "Mock server <consumer>/<provider> failed verification", naming each interaction and what was wanting, and no contract is written | kept |
| A test that panics | Its panic is the test's failure, the engine is told the test failed, and no contract is written ([ADR 0064](decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md)) | kept |
| `MockServerConfig`'s `address` | The mock's address | kept |
| `status()`, `metrics()` | Not provided: the engine says what its mock found as the test ends, not while it runs | dropped |
| A catalogue entry, with `MockServerConfig`'s `address` and `transport_config` | The plugin's own mock, through `janus-plugin-bridge`, started once every interaction of the pact is armed on it, with the configuration as the plugin's test context. Dropping it panics, "plugin mock server failed verification", naming what it found wanting, and no contract is written ([ADR 0131](decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)) | adapted |
| `MockServerConfig`'s `cors_preflight`, TLS, and a `transport_config` for the HTTP mock | Refused by name: the mock serves plain HTTP and answers no CORS pre-flight | dropped |
| `MockServerConfig`'s `pact_specification`, `mockserver_id`, `keep_alive` | Accepted, no effect: the pact's own specification is used | dropped |
| `with_output_dir`, `PACT_OUTPUT_DIR`, else `target/pacts`; `PACT_OVERWRITE` | Where the contract is written, as `<consumer>-<provider>.janus.json`: a Janus contract, not a pact, so a test that reads the pact back reads the contract instead. Tests recording one pair merge into one file, as pact_consumer's do, and an interaction recorded two ways is a `contract-conflict` ([ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)). `PACT_OVERWRITE=true` replaces it | adapted |

### The messages

A message is handed to the test by the builder's iterators, as pact_consumer hands it. Each iterator
opens an engine session, adds the messages of its kind, and hands the test each one as the engine serves
it: its contents and metadata the engine's, with each generator's value filled, and the rest as the
builder built it. Dropping the iterator reports the test's verdict for each message and writes the
contract ([ADR 0130](decisions/0130-hand-pact-consumers-messages-to-the-test-as-the-engine-serves-them.md)).
pact_consumer's own message tests run on the facade (`sdks/rust/consumer/tests/messages.rs`), with one
description changed.

| pact_consumer | Janus | Verdict |
|---|---|---|
| `PactBuilder::new_v3_message`, `message_interaction`, `synchronous_message_interaction`, with an async builder on `PactBuilderAsync` | The same: an asynchronous message, in a V3 message pact or a V4 pact, or a synchronous one, each converted as `janus upgrade` converts that pact's ([ADR 0067](decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)) | kept |
| `given`, `given_with_params`, `metadata`, `json_body`, `body`, `contents_from` on a message | The same. A body's type is not added to the metadata, so a provider whose message has no `contentType` passes, as it does today. A plugin's content type is set up by the engine, as `contents` is ([ADR 0131](decisions/0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md)) | kept |
| `request_json_body`, `request_body`, `request_contents`, `response_json_body`, `response_body`, `response_contents` | The same, for the request and the first response | kept |
| `messages()`, `v3_messages()`, `synchronous_messages()` | The same: each message as the engine serves it, its generators' values filled | kept |
| A test that panics while it processes a message | Its panic is the test's failure, the engine is told the test failed, and no contract is written, as pact_consumer writes no pact | kept |
| A message the test did not take from the iterator | Dropping the iterator panics, "Messages <consumer>/<provider> failed verification", naming each one, and no contract is written: a message no test processed is not recorded as tested. pact_consumer wrote the pact | adapted |
| `request_metadata`, and a `response_body`'s or `response_contents`' metadata | Ignored: the FFI sets no metadata on a synchronous message, so a contract records none | dropped |
| A synchronous message's second and later responses | Not recorded or handed to the test: a contract records a synchronous message's first response, and the test prints that it has more ([ADR 0067](decisions/0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md)) | dropped |
| An asynchronous and a synchronous message with one description and the same states, between one consumer and provider | A contract identifies an interaction by its description and its states, whatever its kind (contract-file spec §4.2), so the second test to write the contract fails with `contract-conflict`. Describe them apart | dropped |

### The patterns

A row's verdict is what the conversion does with the rules the pattern writes.

| pact_consumer | The contract | Verdict |
|---|---|---|
| `like!`, `Like` | `type` | kept |
| `each_like!`, `EachLike`, and their `min` | `each-like`, at least one element unless `min` says otherwise | kept |
| `term!`, `matching_regex!`, `Term` | `regex`, anchored, since pact_consumer's patterns match the whole value (S1.18) | kept |
| `json_pattern!`, `JsonPattern`, `StringPattern`, `strip_null_fields`, and a value with no pattern | `equality`, its members in name order, as pact_consumer wrote them | kept |
| `DateTime`, `datetime!` | `datetime`, with the format | kept |
| `object_matching!`, `ObjectMatching`, with `each_value` | `each-entry`, its values held to the pattern | kept |
| `object_matching!` with both `each_key` and `each_value` | `each-entry`, its keys held to the one and its values to the other, in either order | kept |
| `object_matching!` with `each_key` alone | `each-entry` with the keys held and the values open: today's verifier also compared each member the example names, which `each-entry` cannot say. Give it an `each_value` too | dropped |

## pact (Ruby)

Name another gem in the `Gemfile`, and change nothing else in a test written with the pact gem 2.x's HTTP
or message builders. The facade's gem is `pact_janus_facade`, from the Ruby SDK's release, and it answers to the pact
gem's `require "pact/rspec"`
([ADR 0142](decisions/0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md)):

```ruby
# before
gem "pact", "~> 2.1"
# after
git "https://github.com/rholshausen/pact-janus", tag: "ruby-sdk/v<version>", glob: "sdks/ruby/*.gemspec" do
  gem "pact_janus"
  gem "pact_janus_facade"
end
```

```ruby
require "pact/rspec"

RSpec.describe "AnimalServiceClient", :pact do
  has_http_pact_between "Zoo App", "Animal Service"

  it "finds an alligator by its name" do
    interaction = new_interaction
      .given("there is an alligator named Mary")
      .upon_receiving("a request for an alligator")
      .with_request(method: :get, path: "/alligators/Mary", headers: { "Accept" => "application/json" })
      .will_respond_with(status: 200, body: { name: match_any_string("Mary") })

    interaction.execute do |mock_server|
      expect(AnimalServiceClient.new(mock_server.url).find("Mary").name).to eq("Mary")
    end
  end
end
```

This is the API of the pact gem's 2.x, which runs over `pact_ffi`. A suite written with 1.x's
(`Pact.service_consumer`, `has_pact_with`, `Pact.like`) is not moved by it: 1.x's API is staged plan
S6.1b6e. The same gem runs the pact gem's provider tests:
[`provider-test-migration.md`](provider-test-migration.md#pact-ruby). A bundle with both gems is refused when
`pact` is required.

Each test starts the engine (`JANUS_ENGINE`, else the one the SDK was released with) and ends it as
`execute` returns. The builders record the `pact_ffi` calls the pact gem's make, which the engine makes and
converts. When a conversion loses something, the test prints the engine's finding to stderr, prefixed
`pact-janus:` and naming the interaction, unless its `log_level` is `:error` or `:off`. The pact gem's own
specs of its matchers, generators and builders, and its examples' HTTP, message and Kafka consumer tests, run
on the facade (`sdks/ruby/facade/spec`), and so do its plugin and gRPC consumer tests
(`sdks/ruby/plugin-tests`).

### The suite and its options

| pact gem | Janus | Verdict |
|---|---|---|
| `has_http_pact_between(consumer, provider, opts: {})` | The same, declared once and at the top of a suite, whose examples are a consumer's: those under `spec/pact/providers/`, or with `pact_entity: :consumer` | kept |
| `:pact`, and `spec/pact/` | The same: Pact's examples run only when asked for, with `--tag pact` | kept |
| `opts`' `mock_host`, `mock_port` | The mock's address: `127.0.0.1` and a free port unless they say otherwise | kept |
| `opts`' `pact_dir` | Where the contract is written, as `<consumer>-<provider>.janus.json`: a Janus contract, not a pact. Otherwise it is `pacts`, or the directory beside the application in Rails, as the pact gem has it. Tests recording one pair merge into one file, and an interaction recorded two ways is a `contract-conflict` ([ADR 0065](decisions/0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md)) | adapted |
| `opts`' `pact_specification` | The version of the pact the calls build, before it is converted: V4 unless it says otherwise, and V2 for `"1"` or `"1.1"`, which spells a matcher the same | adapted |
| `opts`' `log_level` | The engine's log level, as `RUST_LOG` is, when no `RUST_LOG` is set | adapted |
| `has_grpc_pact_between`, `has_plugin_http_pact_between`, `has_plugin_sync_message_pact_between`, `has_plugin_async_message_pact_between` | The same, through `janus-plugin-bridge`: see [plugins and gRPC](#plugins-and-grpc) | adapted |

### The builder

| pact gem | Janus | Verdict |
|---|---|---|
| `new_interaction`, `new_interaction(description)` | The same | kept |
| `given(state)`, `given(state, params)`, several states | The same | kept |
| `upon_receiving(description)` | The same | kept |
| `with_request(method:, path:, query:, headers:, body:)` | The same. `query` is a Hash, or a list of Hashes that may name a parameter more than once | kept |
| `path` given a matcher | The path is held to the matcher. In the pact gem only `generate_from_provider_state` worked there, and any other matcher matched no path | adapted |
| A list as a parameter's or a header's value | A list of values. The pact gem's parameter then matched only the last, and its header no single `a, b` line | adapted |
| `will_respond_with(status:, headers:, body:)` | The same | kept |
| A `body` that is a Hash, a matcher or JSON text | The same: the document, or what the matcher says of it | kept |
| A `body` that is an Array with no matcher around it | The list. The pact gem served and recorded `{ "value": [...] }`, so a provider that answers the list failed | adapted |
| A `body` with a `Content-Type` that is not JSON | The body is read as that type, so text is compared as text. The pact gem called every body JSON, and its mock refused the request | adapted |
| A String `body` that is not JSON, with no `Content-Type` | Served as written, as `application/json`, and nothing is asserted about it. Give it its `Content-Type` | dropped |
| `reference(group, name, value)` | Accepted, no effect: a contract records no references. A blank one is refused, as it is by the pact gem | dropped |
| `execute` with a block | The same: the block runs against a mock serving this interaction, given its `url`, `host`, `port` and `transport`, and `execute` answers what the block does | kept |
| `execute_http_pact` with a block | The same: one mock serves every interaction the example has built | kept |
| `reset_pact` | The same, and needed less: a test's interactions are forgotten when it ends. In the pact gem those of a test that failed were still expected of every test after it | kept |
| A request that did not match, or an interaction never called | `InteractionMismatchesError`, naming each interaction and what was wanting, with what the block raised as its `cause`; no contract is written | kept |
| A block that raises | What it raised is the test's failure. The interaction is not recorded, since a test that failed proves nothing of it ([ADR 0064](decisions/0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md)): the pact gem wrote the pact when the mock had been satisfied | adapted |
| `execute` a second time | `InteractionBuilderError`, "interaction is designed to be used one-time only" | kept |

### Messages

| pact gem | Janus | Verdict |
|---|---|---|
| `has_message_pact_between(consumer, provider, opts: {})` | The same, with `opts`' `pact_dir` and `log_level`. The calls build a V4 pact, as the pact gem's do | kept |
| `new_interaction`, `upon_receiving(description)` on a message | The same. A message with no description is refused when it is executed | kept |
| `given(state)`, `given(state, params)` on a message | Each state, with its parameters as given. The pact gem recorded only the last state, wrote each parameter as text (`{ city: "Hobart" }` as `{:city=>"Hobart"}`, `nil` as an empty string), and added the message's `contentType` to them for its own provider side to read | adapted |
| `with_json_contents` given a Hash or a matcher | The same | kept |
| `with_json_contents` given an Array with no matcher around it | The list. The pact gem handed the test `{}`, and recorded that | adapted |
| `with_metadata(hash)`, `with_headers(hash)`, `with_header(name, value)` | The same: a header is an entry of the message's metadata, and matchers and generators work in both. A second `with_metadata` or `with_headers` replaces what the first gave, and `with_header` adds to it | kept |
| The metadata's `contentType` | `application/json`, unless `with_metadata` names another | kept |
| Metadata or a header that is not text | Handed to the test as the value it is. The pact gem recorded it, but handed the test an empty string | adapted |
| `outbox_headers` | The same, when `sbmt/outbox` is loaded | kept |
| `execute` with a block, on a message | The same: the block is given the payload, read as JSON, and the metadata, whose `headers` are the headers, with each generator's value fresh. `execute` answers what the block does | kept |
| A block that raises, on a message | What it raised is the test's failure, and the message is not recorded | kept |
| `with_proto_class`, `with_proto_contents`, `with_pact_protobuf_plugin_version`, `with_plugin`, `with_plugin_contents` | The same, through `janus-plugin-bridge`. The block is given the message's octets, as a binary String. A generator in the contents is refused by name, where the pact gem raised a `NoMethodError` | adapted |

### Plugins and gRPC

A plugin's test runs through `janus-plugin-bridge`, which `JANUS_PLUGIN_BRIDGE` names, and which loads the
plugins installed for the pact gem. Without it, the test fails, naming the plugin. The pact gem's own gRPC,
MATT and protobuf consumer tests run on the facade as they are, and each contract is what `janus upgrade`
writes from the pact the gem wrote, apart from the rows below that say otherwise.

| pact gem | Janus | Verdict |
|---|---|---|
| `with_plugin(name, version)`, `with_pact_protobuf_plugin_version(version)` | The same: the newest version installed that is no older than the one named is loaded, and the contract records which it was. The protobuf plugin's version is 0.6.5 unless the test names one. The plugin is loaded when the test is executed, so one that cannot be loaded fails it then, by name | adapted |
| `new_interaction` with no description, for a gRPC call or a plugin's message | It is described as `a call to <Service>/<Method>` or `a <transport> message`. The pact gem recorded an empty description, which a contract does not have. Two such tests with the same states record one interaction two ways, a `contract-conflict`, so describe them | adapted |
| `given` on those, and several states | Each state, with its parameters as given. The pact gem recorded only the last, and a parameter that is a Hash or a list as text | adapted |
| `with_service(proto_path, "Service/Method", include_dirs)`, `with_request`, `will_respond_with`, `will_respond_with_meta` | The same | adapted |
| `with_content_type`, `with_transport`, `with_plugin_metadata` on a plugin's message | The same | adapted |
| `with_contents` on a plugin's asynchronous message | The plugin is asked to set the contents up. The pact gem asked it nothing, and recorded the JSON text of `{ "contents": … }` as the message, so a provider that answered that text must now produce the message itself | adapted |
| `execute` with a block, for a gRPC call or a plugin's message | The block runs against the plugin's own mock. It is given `nil`, where the pact gem gave the FFI's handle, and then the mock's `url`, `host`, `port` and `transport`. The gRPC mock's port is 3009 unless `mock_port` says otherwise, and `0` is a free one | adapted |
| What a plugin's mock finds | `InteractionMismatchesError`, and no contract is written. Whether a test that never calls the mock fails is up to the plugin: the gRPC one's does ([ADR 0117](decisions/0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md)) | adapted |
| Contents the plugin refuses, or a mock that does not start | The test fails with the plugin's message. The pact gem raised `undefined method 'matched?' for nil` | adapted |
| `with_request` and `will_respond_with` on a plugin's HTTP interaction | Everything they say is recorded and served, and a plugin sets up each body whose `content-type` it claims. The pact gem left out the status, the query and every other header, and recorded no body that no plugin claims | adapted |
| `with_transport`, `with_content_type`, `with_plugin_metadata` on a plugin's HTTP interaction | The last two are accepted, with no effect, as in the pact gem. A transport other than `http` is refused: the interaction is HTTP's | adapted |

### The matchers and generators

A row's verdict is what the conversion does with the rules the matcher writes.

| pact gem | The contract | Verdict |
|---|---|---|
| `match_exactly`, and a value with no matcher | `equality` | kept |
| `match_type_of` | `type`, for each member and element under it; a list may be empty | kept |
| `match_include` | `include` | kept |
| `match_any_string`, `match_regex`, `match_uuid`, `match_iso8601` | `regex`, anchored, since the pact gem's patterns match the whole value (S1.18). A `Regexp`'s flags are the pattern's | kept |
| `match_any_integer`, `match_any_decimal`, `match_any_number`, `match_any_boolean` | `integer`, `decimal`, `number`, `boolean` | kept |
| `match_datetime`, `match_date`, `match_time` | `datetime`, `date`, `time`, with the format | kept |
| `match_each(template, min)` | `each-like`, at least one element unless `min` says more, each held to the template | kept |
| `match_each_regex`, and `match_each_value` on a list | `each-like`, which may be empty, each element held to the matcher | kept |
| `match_each_value` on a Hash | `each-entry`, its values held to the matcher | kept |
| `match_each_kv` | `each-entry`, its keys held to the matcher and its values to the template | kept |
| `match_each_key` | `each-entry` with the keys held and the values open: today's verifier also compared each member the example names, which `each-entry` cannot say. Use `match_each_kv` | dropped |
| `match_semver`, `match_content_type`, `match_not_empty` | `semver`, `content-type`, `not-empty`. Give the first and last an example: with none the mock serves `null`, as the pact gem's does | kept |
| `match_status_code` in a body | The example, held exactly: it is a rule for a status, and `status:` takes a number | dropped |
| `Pact::Matchers::V3::Null`, `Pact::Matchers::V3::Values` | `null`; and for `Values`, the example held exactly, since the rule has no meaning on its own | dropped |
| `generate_random_int`, `generate_random_decimal`, `generate_random_string`, `generate_random_boolean` | The type, with the generator, which the mock fills fresh in each reply | kept |
| `generate_random_hexadecimal` | The same, held to `decimal`, as the pact gem writes it. No value with a letter in it is a decimal, so a provider's reply fails: use `match_regex(/\h+/, ...)` | kept |
| `generate_uuid`, `generate_date`, `generate_time`, `generate_datetime` | The format's `regex`, `date`, `time` or `datetime`, with the generator | kept |
| `generate_from_provider_state(expression:, example:)` | The example, with the generator a verifier fills from the state's values | kept |
| `generate_mock_server_url` | `regex`, and the example: the mock serves the example, not its own URL, which no generator writes yet. Reported when the test runs | dropped |
| A generator's example | A fixed value that fits it, where the pact gem made up one each run, so a second run records the same contract. A date's quoted text is written without its quotes | adapted |
| A generator inside a matcher | The generator. The pact gem wrote Ruby's inspection of the object, `#<Pact::Generators::...>` | adapted |
