# 0120 — A plugin's generators are generators its bridge contributes, on the shape they fill

- **Status**: accepted
- **Date**: 2026-12-03
- **Plan tasks**: S5.14 (a pact plugin's generators in a contract), on S5.9
- **Amends**: [ADR 0106](0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md)
  decision 4's content generator, [ADR 0115](0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)
  decision 6's generator half, [ADR 0116](0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md)
  decisions 4 and 5, and [ADR 0119](0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md)
  decision 2, which gains an exemption
- **Evidence**: [ADR 0048](0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md),
  [ADR 0110](0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md)
  decision 7, [ADR 0113](0113-a-plugins-field-level-rule-and-generator-are-its-bridges-match-field-and-generate-field-on-one-value.md)
  decisions 1 and 4; `plugin-bridge/src/generate.rs` and `src/field.rs`; `fresh_request`'s `fill_slot`
  (`engine/kernel/src/protocol/verification.rs`) and the mock's fill (`protocol/exchange.rs`);
  `upgrade.rs`'s `generator-dropped` for a plugin body; `corpora/verifier/upgrade-disagreements.json`'s
  two `plugins/creditcard-request-generator` entries; component-interfaces spec §7.3 and §9.3.1,
  contract-file spec §7.1 and §8.2

## Context

A plugin has two kinds of generator. A field-level one (`GenerateField`, interface version 2) fills one
value. A content generator (`GenerateContent`) fills a whole body from the generators the pact keeps for
it and the plugin's configuration. The bridge serves both as actions, `generate-field` and
`generate-content`, and a verifier of a v1–v4 pact applies them through the run's actions before it sends
a request (ADR 0110 decision 7, ADR 0113 decision 4).

A contract has no form for either. `janus upgrade` drops both with a `generator-dropped` finding, so a
contract sends the recorded value where the pact sends a fresh one. A provider that notices fails the
contract and passes the pact: `plugins/creditcard-request-generator` does, and is in the upgrade ledger
against this item. A consumer session fills a plugin's response body from a `Fill` it keeps beside the
shape, which the contract does not record (ADR 0116 decision 4). It refuses a field-level generator in
what it serves, because `generate-field` always asks in the provider's test mode (decision 5).

S5.9 gave a declared component's generators a contract form: a shape's `generator` names one, and the
engine asks for it through `generator/generate` wherever it fills a value (ADR 0119 decision 1). That
fits a field-level generator as it is. A content generator raised three questions. ADR 0106 decision 4
said it "is not S5.9's generators, which fill one value". The body it fills is octets, which no
generator can fill today: a verifier tries to decode an octets slot before filling it, and a mock skips
one (S2.15). And the plan item left open whether its record goes on the body's shape or beside the
interaction's `plugins`.

## Decision

1. **A plugin's field-level generator is a generator its bridge contributes,
   `pact-plugin-<name>:generate-field`.** The bridge lists it in its handshake's `contributes.generators`
   when the plugin registers a `generator` entry. The catalogue entry names it as its `generator`, beside
   the `action` it already names. Its `config` is the pact's own form: `{ "generator": { "type", "values"
   }, "path" }`, with `type` as the pact names the generator, its `values`, and `path` as a pact writes
   it (`$.card.number`; `$` when absent). The bridge reads the plugin's test context from the request's
   `context.provider-state`, and its test mode from `context.side`: `provider` is the provider's mode and
   `consumer` the consumer's. A mock can then fill one, and ADR 0116 decision 5's refusal is lifted. The
   `generate-field` action stays, because the v1–v4 path reaches it through the run's actions.
2. **A content generator is a generator its bridge contributes too, `pact-plugin-<name>:generate-content`,
   on the body's shape.** It is the `generator` of the slot's `compare-contents` node. Its `config` is the
   action's argument without `test-context`: the body's `content-type`, its `generators` in the pact's
   form keyed by the pact's paths, and `plugin-configuration`. The bridge asks the plugin as the driver
   asks it, with no test mode on either side. From the engine's side, a whole body is one value of its
   slot, so ADR 0106 decision 4's distinction is the plugin interface's and not the engine's.
3. **A generator on a slot carried as octets fills the whole slot without decoding it.** This holds for
   any component, not only a bridge. Below a slot's root there is no document, so only the root's node
   can have a generator in such a slot. The engine asks with the slot's octets as `example`, a
   `MatchValue` encoded `base64`. An answer encoded `base64` or `text` replaces the slot's octets, and the
   slot keeps its content type. An answer of any other kind is not used, and the slot's recorded octets
   are sent or served, with a failure reported as for any generator. The native binding's
   `GenerateResult` keeps the answer's encoding so the engine can tell the kinds apart.
4. **A content generator's plugin configuration is written as the operator's is** (ADR 0115 decision 3).
   The writer takes the `pact` half out of `config.plugin-configuration` and keeps the `interaction`
   half. The reader puts the `pact` half back from the interaction's `plugins`. Both are
   `legacy::recorded`'s work, beside the operator's.
5. **A bridge's generated values are not checked against their node.** ADR 0119 decision 2 does not
   check the built-in `pact` generators, because a v1–v4 pact may pair a generator with a rule its values
   do not meet. A plugin's generators come from the same pacts and the same builders. In
   `creditcard-request-generator`, the generated number replaces a value that has no rule, so its node
   is the recorded number's equality, and checking would refuse every fresh value. The engine knows a
   bridge by the `pact-plugin` capability its handshake declares. Only `legacy::plugins` reads that
   capability (ADR 0115 decision 8), so the check asks it.
6. **`janus upgrade` and a consumer session write both kinds.**
   - Upgrading places a plugin's field-level generator wherever it places a `pact` generator, and names
     it as decision 1 does.
   - A plugin body's generators become its content generator when the bridge's content generator claims
     the body's type.
   - An interaction that uses a plugin only for a generator names the plugin in `plugins` and `requires`,
     as one with a plugin rule does (ADR 0113 decision 4).
   - A generator that no loaded bridge provides is still `generator-dropped`.
   - A consumer session records generators the same way, in a request and in a response alike.
7. **A mock fills a plugin's body from its shape, as it fills any other.** ADR 0116 decision 4's `Fill`
   is withdrawn. The converted interaction carries its content generator on the body's shape, the armed
   variant carries the components its plan runs (S5.2f2), and the mock asks for the generator through
   `generator/generate` as it asks for any other. A plugin that fails is still logged, and the written
   body is still served.
8. **A verifier of a v1–v4 pact does not change.** It still applies a pact's plugin generators through
   the run's actions (ADR 0110 decision 7, ADR 0113 decision 4). That path is the one S1.1 compares with
   today's verifier, and moving it would change no verdict.

## Alternatives considered

- **Record a content generator beside the interaction's `plugins`.** A verifier and a mock would then
  read generators from two places. Each would also have to know which plugin fills which body, which is
  plugin knowledge outside `legacy/` (ADR 0115 decision 8). A shape's `generator` is already where a
  value's generator lives, at the position it fills (ADR 0048).
- **A new shape member that names an action to fill the slot.** This would be a second way to fill a
  value beside `generator`, with its own failure reporting and its own path through `explain`.
- **One generator per catalogue entry** (`pact-plugin-creditcard:creditcard`). ADR 0113 rejected the
  same thing for actions: a plugin's keys are open text, not names.
- **Decode the body, then fill the document.** A pact plugin cannot decode (ADR 0106), so there is no
  document to fill.
- **Check a bridge's values.** The request fixture's node is an equality, and so is any value a pact
  generates without a rule. Checking would refuse every fresh value, and the contract would again send
  the recorded one.
- **Let any handshake mark its generators unchecked.** That would let any component opt out of a check
  the specification says an engine SHOULD make. Only v1–v4 vocabularies have the reason to.

## Consequences

- `plugins/creditcard-request-generator`'s two upgrade-ledger entries leave. A new fixture,
  `plugins/lines-request-generator`, has a provider that accepts only a body a content generator has just
  filled. It uses the Lua `lines` fixture plugin's `Uppercase` content generator, because the CSV plugin
  0.1.0 answers `GenerateContent` with the body unchanged, so a CSV fixture could not tell a filled body
  from a recorded one. It gives one verdict as a pact and as its upgraded contract. These two fixtures
  are S5.14's exit, with a consumer session that serves a field-level generator's value fresh in each
  reply and records the example with the generator named (`engine/kernel/tests/plugin_fields.rs`).
- A verifier fills only the part that starts the exchange, the request. It used to fill a reply's
  generators too, and only warned when they failed.
- An interaction whose response or message, and not only its request, has a plugin's generator needs
  the plugin (`legacy/pact.rs`'s `has_plugin_rules`), so a consumer session loads its bridge and the
  contract names it.
- Specification changes:
  - contract-file spec §7.1 gains both generator forms, and §8.2's generator paragraph and §8.4's
    `generator-dropped` row narrow;
  - component-interfaces spec §7.3 gains the octets slot and the bridge's exemption, and §9.3.1 gains
    the bridge's `contributes.generators` and the catalogue entry's `generator`.
- `janus upgrade` writes different bytes for a pact with plugin generators. That is a change to what a
  release ships, and needs an `engine` change file. The bridge's handshake changes too, and the bridge
  is released with the engine (ADR 0112), so the two cannot be mismatched in a release.
- A contract that names a bridge's generators needs a bridge from this release or later. An older bridge
  contributes no generators, and `add-interaction` refuses the name (ADR 0085).
- Decision 3 is the first time a generator replaces octets. A declared content component's slot that
  cannot be decoded still fills nothing below its root, as before.
- **Tripwire**: a content generator whose output depends on the test mode. The driver sends none, so a
  mock and a verifier would get the same body where today's tools differ. The other tripwire is a
  plugin whose field-level generator answers differently in the consumer's mode from how today's mock
  fills it.
