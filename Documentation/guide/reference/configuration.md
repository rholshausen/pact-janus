# Configuration file

A project's configuration is one YAML (or JSON) document, conventionally `verifier.janus.yaml`. It says
what a verification run loads and what it may do to the provider. It is read by:

- `janus verify --config <file>`;
- `janus check --config <file>` and `janus explain --config <file>`, for its components;
- an SDK's `Verifier`, through its `config` option (`withConfig` in Java, `.config(...)` in Rust, `config:` in Ruby).

On the consumer side, the SDKs take the same `components` list as an option instead.

## The document

```yaml
version: 1

components:
  - name: csv
    source:
      kind: oci
      reference: ghcr.io/acme/janus-csv:1.2.0
      digest: "sha256:9f2c…"
      auth: { kind: bearer, token: "${REGISTRY_TOKEN}" }
    grants: { fs: [{ path: fixtures, access: read }] }
    limits: { deadline-ms: 5000 }

hooks:
  before-verification: [ ... ]
  state-setup: [ ... ]
  before-request: [ ... ]
  produce-message: [ ... ]
  after-response: [ ... ]
  state-teardown: [ ... ]
  after-verification: [ ... ]
```

| Member | |
|---|---|
| `version` | `1` |
| `components` | the components to load: see [Components and plugins](../more/components-and-plugins.md) |
| `hooks` | hook entries, by point: see [Hooks](../provider-tests/hooks.md) |

## A component declaration

| Member | |
|---|---|
| `name` | required; how contracts and hooks refer to it |
| `source.kind` | `file`, `oci` or `subprocess` |
| `source.reference` | the `.wasm` file, the OCI reference, or the program |
| `source.digest` | `sha256:…`: the artifact must match it |
| `source.args`, `source.cwd` | a subprocess's arguments (no shell) and working directory |
| `source.auth` | registry credentials: `{ kind: bearer, token }` or `{ kind: basic, username, password }` |
| `source.signature` | the Sigstore signer to trust: `issuer`, and `identity` or `identity-pattern`, and optionally `trusted-root` |
| `grants.env` | environment variables it may read |
| `grants.fs` | directories it may read or write: `{ path, access }` |
| `grants.network` | whether it may open connections |
| `limits.deadline-ms` | how long one call may take |
| `limits.instances` | `per-session` (the default: one instance per session) or `per-call` |

## A hook entry

| Member | |
|---|---|
| `name` | required; `[a-z][a-z0-9-]*`, unique within its point |
| `run` | required: `{ kind: http, url, method?, headers?, format?, client? }`, `{ kind: script, path }`, `{ kind: exec, command, args?, cwd?, env? }`, or `{ kind: component, component }` |
| `config` | the hook's own configuration |
| `when` | `{ interaction?, state?, transport? }`: exact names, all of which must match |
| `changes` | the context paths it may change, such as `parts.request.headers` |
| `timeout-ms` | how long one call may take |
| `on-failure` | `abort-run`, `fail-exchange` or `warn` |

## How the file is read

Before the engine sees anything, the file is resolved:

1. every `${VAR}` is replaced from the environment, and an unset variable is an error naming it;
2. every script is read (and a TypeScript one transpiled) and put inline;
3. every relative path is resolved against the file's own directory.

The file has no conditionals, includes or templating beyond `${VAR}`, on purpose: a hook that needs logic
has it in its script, command or component, where it can be tested.

The schema is
[`project-config.schema.json`](https://github.com/rholshausen/pact-janus/blob/main/Documentation/specs/lifecycle-hooks/schemas/v1/project-config.schema.json).
