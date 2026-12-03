# janus-sign-js

The `sign` hook component in JavaScript, with no dependencies, reached through the subprocess binding
(component-interfaces spec §9.3, staged plan S5.13,
[ADR 0121](../../Documentation/decisions/0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md)).

It is [`janus-sign`](../janus-sign) written again: it answers the same handshake, and is held to that
component's conformance cases, [`../janus-sign/conformance/`](../janus-sign/conformance).

- [`pipe.mjs`](pipe.mjs) is the component's end of the pipe, as [`janus-csv-js`](../janus-csv-js) has it.
- [`sign.mjs`](sign.mjs) is the hook: `hook/invoke` at `before-request`.
- [`verifier.janus.yaml`](verifier.janus.yaml) declares it, beside which it starts.

```bash
janus component check --config third-party/janus-sign-js/verifier.janus.yaml sign third-party/janus-sign/conformance
```

It needs Node 18 or later. `cli/tests/cli.rs` verifies with it, and skips without Node unless `CI` is set.
