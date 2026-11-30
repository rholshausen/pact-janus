# 0116 — A plugin owns what its bridge claims, and a mock has it fill its own bodies

- **Status**: accepted
- **Date**: 2026-11-30
- **Plan tasks**: S5.2f2 (recording plugin content); S5.2d, whose verdicts decision 1 corrects; S5.9
- **Amends**: [ADR 0045](0045-refuse-an-interaction-that-needs-a-pact-plugin-by-name-and-verify-the-rest.md)
  decision 1, [ADR 0110](0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md)
  decision 3, and [ADR 0115](0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md)
  decision 6
- **Evidence**: pact-matt-plugin 0.1.1's answers to `ConfigureInteraction`, called through
  pact-plugin-driver 1.2.7; `pact_verifier_cli` 1.5.0 and `janus verify` run against one provider, below;
  `pact_ffi` 0.5.6's `src/plugins/mod.rs`; `pact_matching` 2.2.0's `compare_bodies`, `generate_response` and
  `generators/bodies.rs`; the driver's `find_content_matcher` and `find_content_generator`; pact-plugins'
  CSV example pact

## Context

Building S5.2f2 on the plugin that pact-js's example uses tested two accepted decisions, and both were
wrong.

**Which interactions need a plugin.** ADR 0045 decided this from the pact: an interaction needs a plugin
if its `pluginConfiguration` names one, or if it has a rule that only a plugin provides. But
`pact_ffi` writes `pluginConfiguration` only when the plugin returns some, and the MATT plugin returns
none. Today's verifier never reads `pluginConfiguration` to decide. It loads every plugin the pact's
metadata names, and gives a body to whichever content matcher claims its type.

So since S5.2d, `janus verify` has compared these bodies with its built-in components, without saying so.
Run on one provider:

| Pact | Provider's body | `pact_verifier_cli` 1.5.0 | `janus verify` |
|---|---|---|---|
| CSV example, its `pluginConfiguration` removed | the pact's own | fails: the plugin cannot read it | **passed** |
| MATT, as `pact_models` writes one | `MATTworldMATT\n`, ` MATTworldMATT` or `world` | passes | **failed** |

The first is a false pass, which is what ADR 0045 was written to prevent. S1.1's harness did not catch
it, because every content-plugin fixture came from a plugin that returns configuration.

**What a mock does with a generator.** ADR 0115 decision 6 has a consumer session refuse a plugin's
generator. The CSV plugin returns a date generator for the *response* in pact-plugins' own example.
Today's mock fills that body through the plugin's `GenerateContent`. Refusing it would refuse ordinary
CSV tests. The bridge already serves that call as `generate-content` (ADR 0110 decision 7).

## Decision

1. **A plugin also owns what its bridge claims.** In a pact whose metadata names plugins, an interaction
   needs each plugin that ADR 0045 says it does, and each named plugin whose loaded bridge claims one of
   its bodies' types or its `transport`. `verify`, `explain`, `upgrade` and the facades' builder settle
   this with one function, once the bridges are loaded. A plugin the pact does not name is not
   consulted.
2. **Without its bridge, a plugin's claims are unknown.** When a named plugin has no bridge, an
   interaction that does not itself name a plugin is verified only if no plugin is likely to own it: the
   body that is compared is absent, JSON, XML, a form, multipart or `text/plain`, and it has no
   `transport` other than `http`, `https` or `message`. Any other is refused by name (`no-bridge`). This
   keeps ADR 0045's reason for not refusing the whole pact, which is a gRPC pact with a plain JSON
   interaction in it. Today's verifier ends the run when it cannot load a plugin.
3. **A plugin's claim comes before a built-in component's.** Today's driver takes the first match in a
   hash map, so a type that both claim has no fixed answer. Janus always gives it to the plugin.
4. **A mock has the plugin fill a plugin's body.** When a converted interaction's response body, or its
   message, is a plugin's and has generators, and the plugin's bridge has a content generator for the
   type, the session applies `generate-content` each time it serves the body. The written octets are the
   evidence it records (ADR 0048). When no content generator claims the type, the body is served as
   written, as today. If the plugin fails, the written body is served and the log says so, as today's
   mock does.
5. **A field-level generator in what a session serves is refused by name.** The bridge's `generate-field`
   always asks for the provider's value, so a mock has no way to fill one. In a request, either kind of
   generator is a `lossy` finding, as for `upgrade`, because no mock produces a request. Its contract
   form is still S5.9's.

## Alternatives considered

- **Treat every interaction as needing every plugin its pact names.** It needs no claims, but without
  bridges it would refuse the plain interactions ADR 0045 chose to verify, and it would record a plugin
  on contracts that do not use one.
- **Decide only in the facade, from its `interaction_contents` steps.** It would record MATT's contracts
  correctly, but `verify` and `upgrade` would still get existing pacts wrong, including the false pass.
- **With no bridge, carry on with the built-in components.** That is today's behaviour on `main`, and it
  is how the false pass happened.
- **Serve a plugin's generated body as written.** It is simpler, but the test would see a fixed value
  where today's mock serves a fresh one.

## Consequences

- Some pacts that `janus verify` passed or failed wrongly now get today's verdict. S1.1's fixtures gain
  `plugins/matt-request`, `-mismatch`, and `plugins/csv-unconfigured`, the false pass.
- With no bridge, some interactions that were compared with a built-in component are now refused by name.
- **Tripwire**: a plugin that claims a type decision 2 lists, returns no configuration, and is verified
  with no bridge. Its body would still be compared by a built-in component.
