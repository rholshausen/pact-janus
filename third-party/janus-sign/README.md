# janus-sign

A hook component (component-interfaces spec §8) that signs each request a verification sends, written as
a third party would write one, from [the component author guide](../../Documentation/component-author-guide.md#11-a-hook-component)
and the specification it links. It is its own Cargo workspace and depends on nothing in this repository
(staged plan S5.13,
[ADR 0121](../../Documentation/decisions/0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md)).

At `before-request` it adds `x-signature`, the lower-case hex HMAC-SHA256 over `METHOD\nPATH` keyed by
`config.secret`, to the request's headers. `config.header` names another header. `config.in: query` puts
the signature in a query parameter instead, a change its handshake deliberately does not declare, so an
engine refuses it as `hook-change-refused`: it is there to show that refusal.
[`src/lib.rs`](src/lib.rs) says what it does in full.

```bash
cargo test                                      # frame by frame, natively
cargo build --release --target wasm32-wasip2    # target/wasm32-wasip2/release/janus_sign.wasm
janus component check target/wasm32-wasip2/release/janus_sign.wasm conformance
```

A project declares it and runs it at `before-request`:

```yaml
version: 1
components:
  - name: sign
    source: { kind: file, reference: target/wasm32-wasip2/release/janus_sign.wasm }
hooks:
  before-request:
    - name: sign
      run: { kind: component, component: sign }
      config: { secret: "${SIGNING_SECRET}" }
      changes: [parts.request.headers]
```

[`conformance/`](conformance) holds its cases, which [`../janus-sign-js`](../janus-sign-js), the same hook
in JavaScript, passes through the subprocess binding. `cli/tests/cli.rs` verifies with each against
`tools/test-servers`' `SigningProvider`, which refuses an unsigned request.
