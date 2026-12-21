# The verifier fixture corpus

Staged plan S1.1's corpus: pacts and the providers that answer them, which
[`tools/verifier-diff`](../../tools/verifier-diff/src/main.rs) verifies twice, once with today's verifier
(`pact_verifier_cli`) and once with `janus verify`, and compares interaction by interaction. "Exactly as
today" is measured here: every verdict the two disagree on is either in
[`disagreements.json`](disagreements.json) with its reason, or a failure.

```sh
.github/scripts/pact-verifier.sh target/pact-verifier   # the pinned pact_verifier_cli, checksum verified
.github/scripts/pact-broker.sh start                     # the pinned Pact Broker; prints its URL
cargo build -p pact_janus_cli --bin janus
PACT_VERIFIER_CLI=target/pact-verifier/pact-verifier-linux-x86_64 \
  cargo run -p pact_janus_verifier_diff -- run --broker http://127.0.0.1:9292
```

The broker is needed only by the broker cases (below): without `--broker`, a run that includes
them stops and says so, and `--filter` can leave them out. CI runs this as the `verifier-diff` job, and `cargo test` checks that every fixture and ledger entry
reads without running anything. One case takes about two minutes on its own: when a provider-state
call fails, today's verifier tries it eight times before giving up, where `janus verify` tries it three
(ADR 0044).

## What a fixture is

A directory holding `fixture.json` and the pacts it names. The case id is the directory's path below
this one.

| Member | Meaning |
|---|---|
| `description` | What the fixture is for |
| `source` | Where it came from, for a reader |
| `pacts` | Pact files, relative to the directory |
| `provider` | `{ "kind": "order-service" }`: the sample provider, started with auth off, whose provider-state endpoint is the state callback. `{ "kind": "scripted", "state-callback": "none" \| "ok" \| "fail" \| "fail-once" \| { "values": {...} }, "routes": [...] }`: the harness's own provider, answering each route. `fail` answers every state call with a 500; `fail-once` answers the first with a 503 and the rest with success; `values` answers every setup call with that JSON object, the provider-state values a `ProviderState` generator reads |
| `expected` | `pass` or `fail`, when the source says what the run should conclude. Today's verifier is held to it, so a fixture it disagrees with is a fixture translated wrongly |
| `mutations` | Also run every interaction against mutated responses |
| `broker` | Fetch the pacts from a Pact Broker instead of files, and publish results back (below) |
| `filter` | Today's `--filter-*` options, given to both verifiers (staged plan S1.13): `description`, `state`, `no-state`, `consumers`. An interaction it leaves out is absent for both. Not with `mutations` or `broker` |

A message (staged plan S1.7) is a route too, the one a message provider honouring it answers with:
a `POST /` whose body is today's verifier's request for the message (its `description`, its
`providerStates`, and a synchronous message's `request`), answered with the message, labelled with its
content type, and its metadata as base64 JSON in a `Pact-Message-Metadata` header. Both verifiers ask
the provider's own URL for it, `janus verify` through the `produce-message` hook it adds itself (ADR
0046). `cargo run -p pact_janus_verifier_diff -- routes <pact>...` prints the routes a provider
honouring a pact's interactions answers with, HTTP or message, as `provider.routes` takes them. A
message's mutations leave its status alone: a status is not part of a message.

The scripted provider recognises a request strictly by its example: method, path, query, the headers
the route names, and the body when the route has one. It answers anything else with a 404, as pact's
mock server does, so a verifier that sends the wrong request fails as it would against a real
provider. When several routes recognise a request, the one whose `states` were just set up answers.

A value a generator produces cannot be recognised by example, since it changes on every run. A route's
request may name `patterns` for those: a regular expression the whole value must match, keyed by its
position, `path`, `query.<name>`, `headers.<name>`, `body` followed by a JSON pointer (`body/one`), or
`form.<name>` for every value of a name in a form body.
The example's value at that position is ignored, and everything else is still recognised strictly, so
a verifier that sends the recorded value where a generated one belongs still gets a 404. The
`generators/` fixtures (staged plan S1.4) use them.

Each verifier gets its own, freshly started provider, so nothing one verifier does to a provider (the
states it set up, a callback it has already made fail) changes what the other sees.

A mutation changes one thing in an interaction's response: the status, a header, a body value (to
another of its type, or to another type), a member removed, an array emptied or lengthened, a member
added. Its id says which, as in `order-service/mutations/0/0/body/$.shippedAt/same-type`, which is
pact 0, interaction 0. Nothing says which verdict a mutation should get. Both verifiers must give
the same one.

## Broker fixtures

A fixture with a `broker` member (staged plan S1.3) is published to a real Pact Broker, the Ruby
broker's own image at the version [`pact-broker.json`](../../tools/verifier-diff/pact-broker.json)
pins, and both verifiers fetch it from there. Each verifier's pacts are published under a prefix of
their own on every pacticipant name, so what one verifier publishes changes nothing the other
fetches, as each gets a provider of its own.

| Member | Meaning |
|---|---|
| `publish` | How a pact is published, by its file name: `version` (default `1.0.0`), `branch` (default `main`), `tags`. A pact not listed takes the defaults |
| `results` | Verification results there before the run, as an earlier provider build left them: `pact`, `provider-version`, `provider-branch`, `success`. This is how a fixture makes a pact *not* pending |
| `verify` | The options both verifiers get, in today's verifier's terms: `selectors` (consumer version selectors, as the broker reads them), `enable-pending`, `include-wip-pacts-since`, `provider-version` (default `1.0.0`), `provider-branch`, `publish` |
| `expected-published` | What the source says the run publishes for a pact, by its file name: `pass`, `fail` or `absent`. Today's verifier is held to it, as to `expected` |

A broker case is also compared on what each run published: key `<pact>/published`, read back from the
broker, `absent` when the run published nothing for that pact. An interaction the selectors did not
fetch is `absent` too. The case's pacts must share one provider, must not also be mutated, and their
interaction descriptions must be unique across them: today's report does not always say which
consumer a result is for, and the broker decides the order.

Each verifier reaches the broker through a recording proxy. What it asked (method, path, body,
status, with its prefix and the proxy's address replaced by `{prefix}` and `{broker}`) is in the
case's `broker` member of `run --json`'s output, and in `<case>/today|janus/broker-traffic.json`
under `--keep`. It is recorded, not yet compared.

`janus verify` is given today's option spellings (`--broker-url` and the rest), which it takes as
they are (S1.13's table records them). Its summary names the pacts it fetched (`consumers`), so an
interaction of a pact it did not fetch is `absent` there too.

## What is here

- `order-service/`: the sample provider's own v3 pact against the sample provider, and its mutations.
- `examples/`: the pacts of pact-js's provider examples and of pact-jvm's JUnit 5 provider tests, each
  with a provider answering as the example's own does (staged plan S1.15, ADR 0056 decision 5). The
  SDKs' ported example suites verify the same pacts, so a verdict here is the one their tests
  expect. Their message pacts that S1.7 already had are in `messages/`.
- `broker/`: pacts fetched from a broker: the sample provider's own pact; pending, and not pending
  because the provider's main branch verified it before; work in progress; a pact the selectors do
  not fetch; and pending asked for with no selectors, where today's verifier uses the broker's older
  endpoint and reports no pending status.
- `state-callbacks/`: provider-state callbacks that misbehave in ways the compatibility suite does not
  cover, such as `fails-once`, an endpoint that fails while it warms up.
- `generators/`: request generators applied before sending (S1.4), recognised by `patterns`. In a
  form body both verifiers apply them (ADR 0038; pact_verifier_cli 1.3.5 sent them unapplied, and
  1.5.0 fixed that, pact-reference#588). In an
  XML body both verifiers write the same bytes, so the provider recognises them exactly.
- `connection/`: the provider connection options, `--header`, `--base-path`, `--request-timeout` and
  TLS (S1.5).
- `plugins/`: pacts whose bodies a pact-plugins plugin owns (S5.2d, ADR 0110): pact-plugins' CSV example,
  over HTTP, its request body filled by the plugin's content generator, and its protobuf JVM example's
  messages, each passing and failing. Three have no `pluginConfiguration`, so only the body's type says
  whose it is (S5.2f2, ADR 0116): `matt-request` and its mismatch, whose plugin returns none, and
  `csv-unconfigured`, which a verifier that skips the plugin passes and today's fails. Both verifiers load the plugins
  `plugin-bridge/pact-plugins.json` pins from `PACT_PLUGIN_DIR` (`.github/scripts/pact-plugins.sh`
  installs them), and `janus verify` reaches them through `janus-plugin-bridge`, which
  `JANUS_PLUGIN_BRIDGE` names, as CI's job sets them. And the gRPC area calculator's (S5.2e, ADR 0111),
  the pact pact-plugins' Go consumer wrote, carried over the protobuf plugin's `grpc` transport: a
  provider of kind `area-calculator`, `{ "kind": "area-calculator", "answers": "areas" | "nothing" |
  "error", "requires": "<name>=<value>" }`, is `plugin-bridge/examples/area_calculator.rs`, which `JANUS_AREA_CALCULATOR` names, answering
  each shape's area, an answer with none, or a gRPC `INTERNAL` status, and, with `requires`, refusing a
  call whose metadata does not have that value (S5.2i, ADR 0114: `grpc-area-calculator-header` gives it
  with `--header`, and `-no-header` does not). Both verifiers reach it at the
  provider's port, with no `--transports` entry, as pact-plugins' examples verify it.
- `bodies/`: bodies that are not JSON, and how a reply's content type is read (S1.6, ADR 0036): a
  reply with no `Content-Type`, one labelled with a type the pact's does not agree with, a regex on
  a text body and an `application/octet-stream` body; and XML (S1.22, ADR 0039): the rules pact-jvm's
  XML builder writes, and a root element in a namespace the pact does not name, a deliberate difference;
  and multipart (S1.23, ADR 0040): a `multipart/form-data` body with rules on a field and a JSON file
  and a base64 PNG, and `every-body-kind`, one v3 pact with an XML, a form, a multipart and a binary body;
  and `content-type-rule-with-a-space`, a rule on the `Content-Type` header that today checks a second
  time against the reply's type written without the space, and `content-type-extra-parameter`, a reply
  that adds a parameter the header check allows and today's second check does not; both deliberate
  differences (S1.26, ADR 0043); and what today's verifier decides before it compares a body (S1.42, ADR
  0137): `unlabelled-reply`, each body type answered with no `Content-Type` or one that is not a type, and
  `empty-reply`, a rule on a whole body answered with none.
- `headers/`: headers v1–v4 compare as lists, framed by the reply another way than the pact writes
  them (S3.3, ADR 0082): `list-values`, a `Vary` with no space after its comma and a `Cache-Control`
  sent as two field lines, which the upgraded contract compares as `http:list`. `parameters` is an
  `Accept` the reply sends with a quality or its charset in another case, one media type and a list
  of them, which today's verifier compares as media types (S3.4, ADR 0083); the upgraded contract
  compares the list exactly, as its judgement says. `parameters-exact` is another header with a
  parameter the reply adds, which today's verifier compares as text and fails.
- `matching-rules/`: the rules about a collection's entries, which no pact-specification case covers
  (S1.24, ADR 0042): `values`, `each-key`, `each-value` and `array-contains`, each with replies that
  match and that do not, and mutations. `each-value-nested` puts rules below an `eachValue` matcher's
  values (`$.chips.*.amount`), which pact_verifier_cli 1.3.5 ignored and 1.5.0 applies
  (pact-reference#586, ADR 0107), with mutations. `status-code` is v4's `statusCode`
  rule on a response's status (S1.35, ADR 0057): every class and a list of codes, one reply outside its
  class, and mutations that step each status past its class's edge. `ignore-order` is pact-jvm's
  `unorderedArray` rule, with and without its bounds, which both verifiers fail as a plugin's rule
  nobody provides, and the upgraded contract fails by name as `pact:ignore-order` (S2.17, ADR 0073).
  Beside `type` in an `OR`, it decides nothing, and all three pass the reply by `type` (S2.18).
- `messages/`: message pacts (S1.7, ADR 0046): pact-js's message example, an asynchronous event under
  matchers with its queue in its metadata, answered by the provider's own message factory; pact-jvm's
  v3 message, v4 message with metadata rules, and v4 synchronous message; a v4 pact that mixes an HTTP
  interaction and a message; and `error-status`, a producer that answers the message with a 500, which
  today's verifier passes and `janus verify` fails, a deliberate difference. `contents-type-as-metadata`
  is v4 messages whose contents name a type, answered with it, another or none (S1.43, ADR 0138).
- `compatibility-suite/`: the [pact-compatibility-suite](https://github.com/pact-foundation/pact-compatibility-suite)'s
  HTTP provider scenarios, V1 to V4, and its V3 and V4 message provider scenarios (Apache-2.0), each
  pact built as the suite's own harness builds it, its broker scenarios as broker fixtures, and its
  message provider as the suite's message proxy answers.
  Generated: `cargo run -p pact_janus_verifier_diff -- import-compatibility-suite <checkout>`
  rewrites the directory, and its `import.json` records the commit and every scenario skipped, with
  the plan item that will let it in.

## The ledger

[`disagreements.json`](disagreements.json) lists every disagreement by case and key (`run` for the
whole run, `<pact>/<interaction>` for one interaction, `<pact>/published` for what a broker case
published) with both verdicts and a reason. A reason
starts with what accounts for it: the staged-plan item that closes it (`S1.6: …`), or the ADR that
makes it deliberate (`ADR 0007: …`). The harness fails on a disagreement the ledger does not list,
on one listed with the verdicts the other way round, and on an entry nothing disagrees on any more,
so closing a gap means deleting its entries in the same change. `run --skeleton` prints entries
for the unexpected disagreements, to fill in once each has a reason.

The comparison is by verdict. Where both verifiers fail an interaction for different reasons, for
example Janus because it refuses a matching rule it does not compile yet (such as `eachValue` on a
header, ADR 0042) and today's verifier
because the body differs, that counts as agreement. The ledger entry for the passing case with the same
rule is what records the gap.

## Upgraded contracts

Every case whose pacts all convert into contracts with every interaction is run a third time
(staged plan S1.19, [ADR 0048](../../Documentation/decisions/0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md)):
`janus upgrade` converts each pact, and `janus verify` verifies the contracts against a provider of
their own. Each verdict is compared with `janus verify`'s on the pact itself. That is plan-grammar spec
§4.4's two-path agreement, observed against a provider rather than over captured values. A message
converts too, and is asked of the same producer (S2.12, ADR 0067). An
interaction that needs a plugin converts through its bridge (S5.2f1, ADR 0115), so the `plugins/` cases
are compared too.

[`upgrade-disagreements.json`](upgrade-disagreements.json) is this comparison's ledger, with
`pact` and `contract` in place of `today` and `janus`, and it is held to the same rules: a difference
it does not list fails the run, and so does an entry nothing differs on any more. A reason names what
accounts for the difference. Most are a loss `janus upgrade` reports as a finding, because the shape
language cannot say what v1–v4 do there.
