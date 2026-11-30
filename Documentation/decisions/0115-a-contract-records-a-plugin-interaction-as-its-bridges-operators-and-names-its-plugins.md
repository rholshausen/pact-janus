# 0115 — A contract records a plugin interaction as its bridge's operators, and names its plugins

- **Status**: accepted; what a consumer session does with a plugin's generator (decision 6) is
  [ADR 0116](0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md) decisions 4 and 5's
- **Date**: 2026-11-30
- **Plan tasks**: S5.2f (the consumer side), split here into S5.2f1–S5.2f4; S5.9, which a plugin's
  generators wait on
- **Evidence**: [ADR 0045](0045-refuse-an-interaction-that-needs-a-pact-plugin-by-name-and-verify-the-rest.md),
  [ADR 0065](0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md),
  [ADR 0066](0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md),
  [ADR 0074](0074-redact-credentials-from-what-the-engine-records-and-reports.md),
  [ADR 0106](0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md),
  [ADR 0110](0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md),
  [ADR 0111](0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md),
  [ADR 0113](0113-a-plugins-field-level-rule-and-generator-are-its-bridges-match-field-and-generate-field-on-one-value.md);
  contract-file spec §3.2, §4.2, §5.6 and §7; component-interfaces spec §7.1 and §9.3.1; `pact_ffi`
  0.5.6's `src/plugins/mod.rs`; pact-plugin-driver 1.2.7's `configure_interaction` and
  `start_mock_server_v2`; pact-protobuf-plugin's `start_mock_server`; pact-js at `8a8f27a9`
  (`examples/plugins`, `src/v4/http`, `src/v4/message`); pact-jvm's `PactBuilder`; the pacts under
  `corpora/verifier/plugins/`

## Context

S5.2f is what is left of S5.2: the facades' plugin DSLs, mocks for what they configure, and a form in a
Janus contract for the result. A facade records a contract, never a pact, so nothing can be recorded
until that form exists. `janus upgrade` drops a plugin interaction for the same reason (ADR 0045
decision 4).

**What today's libraries do.** `pactffi_using_plugin` loads a plugin. `pactffi_interaction_contents`
finds the content matcher that claims a content type and calls its `ConfigureInteraction` with what the
test wrote. The plugin answers with a body, rules, generators and metadata, and with two kinds of
configuration: the interaction's, and the pact's, which `pact_models` merges into `metadata.plugins`
across the whole file. A content type no plugin claims is set up by the core instead.

pact-js's plugin example is MATT content in an HTTP request and response, with no plugin transport.
Its API also has `startTransport`, which starts the plugin's own mock.

Four things make the form a decision:

- **Size.** The pact's configuration can be large. The protobuf plugin keeps its file descriptors there:
  27 KB for the two messages of `protobuf-message`. A pact holds it once. A contract that copied it into
  every body would hold it once per body.
- **Placement.** It decides what the plugin compares, so it cannot be in top-level `metadata`, which is
  outside a contract's identity (contract-file spec §3.2).
- **Merging.** Two test files that record one interaction must record the same bytes (ADR 0065).
  Configuration merged over a session depends on which interactions came before.
- **The plugin's version.** A run has to know which plugin to load. `requires` names a major version
  only, and every plugin in the corpus is 0.x.

## Decision

1. **A body a plugin compares is recorded as its bridge's operator.** The slot's shape is
   `pact-plugin-<name>:compare-contents`, a component operator like any other, whose members are the
   action's argument (component-interfaces spec §9.3.1) and whose example is the body's octets. It
   compiles to its own action (§7.1), the one a v1–v4 pact's body already compiles to. A request body
   has `allow-unexpected-keys: false` and a response or message body `true`, as `pact_matching` compares
   each. Status, headers and metadata keep the shapes `janus upgrade` gives them.
2. **An interaction names its plugins.** It gains an optional `plugins` member, a list of
   `{ name, version, configuration? }` sorted by name. It also lists each bridge in `requires`
   (`matcher/pact-plugin-<name>`). A run given `options.plugin-bridge` declares a bridge for each plugin
   a contract's interactions name, as it does for a pact's (ADR 0110 decision 6). Without a bridge the
   requirement is `component-unavailable`, and nothing is verified in part.
3. **A plugin's pact configuration is stored once, by its digest.** `configuration` is `sha256:` and the
   digest of the configuration's canonical JSON. The contract's top-level `plugin-configurations` maps
   each digest to its value. The operator's `plugin-configuration` keeps the `interaction` half and
   leaves out the `pact` half, which the reader puts back from the interaction's `plugins`. A reader
   refuses, as `contract-invalid`, a digest with no value and a value that does not match its digest.
   The interaction names the digest, so a change of configuration changes the interaction. Merging
   takes the union of the maps, where the same key always has the same value. An entry no interaction
   names is not written.
4. **A recorded interaction's configuration is what the plugin returned for that interaction,** never
   the session's merged configuration, so it does not depend on what else the session recorded. An
   upgraded interaction's is the pact's whole configuration for the plugin. A pact does not say which
   part an interaction uses.
5. **An interaction over a plugin's transport is recorded as the exchange its bridge drives**
   (ADR 0111). Its `transport.kind` is the bridge's (`grpc`). Its `request` part holds `pact` and `key`,
   and its `response` part's `verdict` has the shape `pact-plugin-<name>:verdict`. The pact in `pact`
   holds this interaction alone, with the plugin's configuration taken out and put back as in decision
   3. `provider-state` is an exchange's value and is never recorded. Credentials in the pact's request
   metadata are redacted as the contract is written. ADR 0074's paths name slots of the prepared
   request, and do not reach inside this pact.
6. **A field-level rule is recorded as its bridge's `match-field`,** as an operator on the value.
   An operator passes one object where the v1–v4 compiler passes two arguments (ADR 0113), so the bridge
   also accepts one object, with the recorded value as `expected`. A plugin's generator has no contract
   form, because a declared component's generators cannot be loaded until S5.9. Upgrading one is a
   `lossy` finding naming it, and the contract replays the recorded value. A consumer session refuses
   one by name. It never serves a fixed value where today's mock serves a fresh one.
7. **Upgrading needs the bridge too.** A pact does not say which content types, transports or rules its
   plugins provide. Their handshakes do. So `upgrade/pact` takes `options.plugin-bridge`, as
   `verification/explain` does, and `janus upgrade` sets it as `janus verify` does. An interaction that
   cannot be verified through its bridges (ADR 0110 decision 5), or that has no bridge, is dropped as
   before, and its `interaction-dropped` finding says why. With no option, `upgrade/pact` loads nothing
   and stays document in, document out. A subsumption check that upgrades a pact passes none.
8. **The kernel learns nothing about plugins outside `legacy/`.** The contract model carries `plugins`
   and `plugin-configurations` as data. Declaring bridges from them, putting configuration back and
   taking it out are all `legacy::plugins`' work.
9. **A facade configures an interaction through two more steps of `add-pact-interaction`,** named for
   the FFI calls (ADR 0066): `using_plugin` (`plugin`, `version`) and `interaction_contents` (`part`,
   `content-type`, `contents`). `consumer-session/create` takes `config.plugin-bridge`, the same object
   as a verification's option, and `using_plugin` loads the bridge into the session. The bridge answers
   `ConfigureInteraction` through an action, `<component>:configure-contents`, as it answers
   `GenerateContent` (ADR 0110 decision 7), so the component interface needs no new operation. The step
   applies the answer as `pactffi_interaction_contents` does, for each kind of interaction. A type that
   no plugin claims is set up as the FFI's core does it. With no `plugin-bridge`, `using_plugin` is
   refused by name.
10. **S5.2f is four items:**
    - **S5.2f1** the contract form: `janus upgrade` writes it and `janus verify` verifies it, for content,
      transports and field-level rules;
    - **S5.2f2** recording plugin content: decision 9, the HTTP mock, messages handed to the test, and
      pact-js's `usingPlugin`, `pluginContents` and `withPluginContents`. It meets S5.2f's exit;
    - **S5.2f3** a plugin transport's mock, and pact-js's `startTransport`;
    - **S5.2f4** pact-jvm's plugin DSL, over what S5.2f2 and S5.2f3 build.

    **How the mock in S5.2f3 is started and judged is not decided here**, and needs an ADR of its own.
    `StartMockServer` takes the whole pact before it listens, then matches requests itself, and the test
    is judged from `GetMockServerResults`. A Janus mock is started first and armed one variant at a time,
    and the engine matches what arrives. The recorded form in decision 5 does not depend on the answer.

## Alternatives considered

- **Carry the v4 interaction whole, as a pact inside the contract,** and verify it through the legacy
  path. Its verdicts would match the pact's by construction, generators included. But every reader of
  `parts` and `selection` (explain, redaction, reports, the subsumption check) would need a second
  case, and an HTTP interaction would lose its ordinary status and header shapes because of its body.
  Decision 5 does this only where the plugin owns the whole exchange.
- **Copy the pact's configuration into each body.** It needs no new top-level member, but a suite's
  contract would grow with its bodies times its descriptors.
- **Put it in `metadata`, as a pact does.** A change to it would not change the contract's identity, so
  a broker could treat a changed contract as already verified.
- **A general way to share any value by reference.** A marker inside a shape cannot be told from data
  (ADR 0007), and nothing but a plugin's configuration needs it.
- **Put the plugin's version in `requires`.** `min-version` is a major version on purpose (contract-file
  spec §7), and a plugin is loaded at the version the interaction was configured with.
- **Record the session's merged configuration, as `pact_models` does.** The same interaction recorded
  by two test files could then differ, and their contracts would conflict.

## Consequences

- S1.1's harness compares each plugin fixture with its upgraded contract, which it cannot do today:
  `upgrade` drops every interaction in them. The request-generator fixtures are expected to differ where
  the provider notices a stale value. Any that do go in the upgrade ledger against S5.9.
- The contract format gains two optional members, so the schema change is additive. An engine from
  before this ADR does not know them, but still refuses the interaction when it has no bridge, because
  of `requires`.
- The brokers' content SHA for a Janus contract reads its interactions (S4.3c). Each interaction names
  its configuration's digest, so the SHA changes when the configuration does, with no broker change.
- `janus check` cannot compare a plugin's operator, which stays opaque as any undeclared one does
  (component-interfaces spec §7.5).
- Not yet measured: how large upgraded contracts get. Each interaction in an upgraded contract names the
  pact's whole configuration, stored once.
- **Tripwire**: a plugin that needs configuration returned for another interaction. Decision 4 would
  then record too little, and the contract would fail where today's pact passes.
