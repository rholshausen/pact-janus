# 0114 — A transport may prepare the request hooks see, and a send may answer with output

- **Status**: accepted
- **Date**: 2026-11-30
- **Plan tasks**: S5.2i (a plugin transport's request filter and output); amends
  [ADR 0111](0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md)
  decisions 2 and 5, and fixes two gaps in
  [ADR 0074](0074-redact-credentials-from-what-the-engine-records-and-reports.md) decision 7
- **Evidence**: ADR 0111; lifecycle-hooks spec §3.3 and §4.3; component-interfaces spec §5 and §9.3.1;
  `pact_verifier` 1.5.0's `verify_interaction_using_transport`, `RequestFilterExecutor::call_non_http` and
  `verify_interactions`' printing of a plugin's output; pact-jvm's `RequestData`, the parameter a JUnit 5
  test changes before the plugin verifies; pact-plugin-driver 1.2.7's `InteractionVerificationData`;
  the protobuf plugin's `build_grpc_request` and `verify_interaction`; `pact_verifier_cli` 1.5.0 run
  against pact-plugins' area calculator

## Context

Today's verifier asks a plugin to prepare a request, adds the `--header`s to its metadata, hands the
body and the metadata to the request filter (`call_non_http`), and asks the plugin to verify with what
the filter returned. The filter is how a gRPC provider that needs a token is verified. Only the Rust
library's users can give one: the CLI and the FFI configure none, and pact-js's filter is an HTTP proxy a
gRPC call does not go through. pact-jvm gives a JUnit 5 test the same data as its `RequestData`
parameter. The plugin's output lines are printed under the interaction, whether it passed or failed.

ADR 0111 made the exchange one `transport/send`, with prepare and verify inside the bridge. So a
`before-request` hook runs before there is a request. It sees what the request will be built from:
`pact`, `key` and `provider-state`. That leaves three problems:

- A hook cannot add metadata to the request, which is what a request filter is for.
- A hook that declares `parts.request.pact` can rewrite the pact the plugin compares the answer with. That
  is the expectation, not the request, and a lifecycle hook must not edit the evidence (§3.6).
- The output is inside the verdict, and no report prints it.

Once a filter can add a credential, the report must not repeat it, and two gaps in redaction would let it:
the engine reads `credential-members` only for the kinds its embedding has, never for a kind only a
declared component provides; and an executed plan's scrubbing skips the several mismatches one node can
find (ADR 0110), which are the ones reported.

The output is also not plain text. The protobuf plugin colours it with ANSI escapes whether or not it
goes to a terminal, and the engine's text must be plain, because every SDK prints it as it comes (ADR
0059) and the CLI does its own colouring from segments (ADR 0054).

## Decision

1. **A transport may build its request in a call of its own, `transport/prepare`.** A kind says so with
   `prepares: true` in its `TransportContribution`; an in-tree transport says so in code. For a driven
   exchange of such a kind, the engine calls `transport/prepare { instance, parts }` after the states are
   set up, with the parts it would otherwise have sent. The answer's `parts` are the request, and they are
   what `before-request` hooks see and may change. A failed prepare fails the exchange as a failed send
   does (`component-failed` naming `transport/<kind>`), and no hook runs at `before-request`. Teardown
   still runs. A kind that does not prepare is driven as before, with no extra call.
2. **The send carries both.** `transport/send` gains `prepared-from`, the parts `prepare` was given,
   beside `parts`, the prepared request as the hooks left it. No hook sees `prepared-from`, so none can
   change what the exchange is compared with. The component keeps nothing between the two calls, so it
   does not matter whether one process answers both.
3. **A plugin transport's request is its body and its metadata.** Every plugin transport the bridge drives
   prepares. `prepare` reads `pact`, `key` and `provider-state`, as ADR 0111's send did, calls the
   plugin's `PrepareInteractionForVerification`, adds the instance's `headers` to the metadata, and answers
   with a `request` part of:
   - `metadata`: the metadata values that are JSON, by name;
   - `binary-metadata`: those that are octets (gRPC's `-bin` keys), by name, each base64 text;
   - `body`: the request's octets, labelled with the plugin's content type, when there is a body.

   Both metadata slots are always there, so a filter can add to either. A name in both is refused as
   `invalid-config`, since the plugin takes one value per name. `send` reads the pact from
   `prepared-from`, and calls `VerifyInteraction` with the request it was given. The `--header`s come
   before the filter, as today, so a filter sees them and wins. Over HTTP they come after it (ADR 0035).
4. **A slot the request does not have is ignored.** A filter written for HTTP declares `headers`, and the
   pact-js facade's always answers with it, so one filter meets both kinds of request in a pact with
   both. It changes nothing on a plugin transport, as today's pact-js filter never sees a gRPC call.
   A filter for both declares `headers` and `metadata` and returns the request it was given, changed.
5. **A send may answer with `output`,** lines for a person to read, beside its `reply`. They are not a
   reply and nothing scores them. The bridge's verdict no longer holds the plugin's output: it is the
   send's. The engine puts the lines on the interaction's result as `output`, whether it passed or failed,
   after removing terminal control sequences and the other control characters, splitting them at line
   breaks, and replacing every credential it knows of (decision 6). The report prints them under the
   result, before its mismatches, without any blank lines at the start and end. So `janus verify` and both
   SDKs print them, and none of them changes.
6. **A credential a filter adds is not repeated.** The bridge declares `authorization`,
   `proxy-authorization` and `cookie` in `request.metadata` as each kind's `credential-members`
   (component-interfaces spec §5.8). The engine reads those of every kind a run's scope provides,
   including a kind only a declared component has, and of the kinds of a bridge loaded when a broker's
   pact arrives. Scrubbing covers each mismatch a node found, a failed prepare's or send's error, and the
   output. A credential under any other name is not known to be one, as over HTTP.

## Alternatives considered

- **Keep one send, and have the bridge call the hook.** The engine is the only caller (spec §5.3), so a
  component cannot call back into it. ADR 0103 turned the same need into the component asking in its
  answer.
- **`prepare` answers with the request and the pact together, and the hooks see both.** This needs no
  `prepared-from`, and the hook that can rewrite the expectation stays. Refusing a change to some slots of
  a part would be a rule the kernel would have to know per transport.
- **The bridge remembers the pact between the calls, by exchange.** A process that died in between would
  lose it, and the component would have to know which prepared requests were never sent because a hook
  failed. Sending the pact twice costs a copy over a pipe.
- **No declaration: call `prepare` on every transport and read `operation-unsupported` as "no".** Every
  HTTP exchange would pay for a call that only a bridge answers.
- **One metadata slot, with octets tagged inside it** (`{ "encoded": "base64", … }`). A JSON value may be
  any object, including one of that form, so a reader could not tell them apart.
- **Refuse a slot the request does not have.** It would name a filter written for the wrong transport, and
  would fail every gRPC interaction verified through the pact-js facade with any `requestFilter`.
- **Leave the output in the verdict, and have the report read it there.** The kernel would read inside a
  document only the bridge defines, and only for one kind. Any transport can have something to say.
- **Keep the plugin's colours.** They would reach CI logs and SDK consoles that do not want them, and a
  component could send a terminal any escape sequence it liked. Reading them as segments would be the
  engine parsing someone else's text for style.

## Consequences

- S5.2i's exit: a `before-request` hook that adds an `authorization` metadata value passes against an
  area calculator that demands it and fails without the hook, and the report prints the plugin's lines. An
  S1.1 fixture holds `--header` on a plugin transport to today's verifier. `pact_verifier_cli` takes no
  filter, so S1.1's harness cannot hold the filter itself to today's verifier.
- A hook that read `parts.request.pact`, `key` or `provider-state` on a plugin transport no longer finds
  them. The interaction and its states are in the hook's context, as for any exchange.
- The transport interface gains one operation and three optional members (`prepares`, `prepared-from`,
  `output`). Out-of-tree transports are not generally available (ADR 0104), and the bridge is released with
  its engine (ADR 0112), so there is no older pair to keep working.
- A declared transport's `credential-members` now take effect for a kind the embedding does not have, in a
  consumer session and in `explain` as well as in a run.
- **Tripwire**: a filter that needs to see something of the exchange the prepared request does not carry,
  or a plugin whose output says something only its colours do.
