# Components and plugins

Everything in Pact Janus that knows about a protocol or a data format is a **component**: the HTTP
transport, the JSON, XML, YAML, form, text and multipart content types, the OAuth2 hook, Pact's generators. They
are built in, and use the same interfaces a component you add would.

## Built in

| Component | What it does |
|---|---|
| `http` | the HTTP transport: the mock server, and the client that reaches a provider |
| `json` | `application/json`, `application/*+json` and `application/graphql` bodies |
| `text` | every other `text/*` body |
| `xml` | `application/xml`, `text/xml`, `application/*+xml` and `text/*+xml` bodies |
| `yaml` | `application/yaml`, `application/x-yaml`, `text/yaml`, `text/x-yaml`, `application/*+yaml` and `text/*+yaml` bodies |
| `form` | `application/x-www-form-urlencoded` bodies |
| `multipart` | `multipart/*` bodies, each part read by its own type's component |
| `oauth2` | a hook that fetches a client-credentials token and adds it to requests |
| `pact` | Pact's generators, and reading v1–v4 pact files |

A body that no component claims is compared as bytes. A component you declare cannot have a built-in one's
name, and is asked before it for a type they both read.

## Adding a component

A component you add is **declared**, never discovered: a project lists the components it loads, and a
contract records the ones it needs. A run missing one fails before anything is sent, as
`component-unavailable`, naming it.

On the provider side, components are declared in [`verifier.janus.yaml`](../reference/configuration.md):

```yaml
version: 1

components:
  - name: csv
    source: { kind: oci, reference: ghcr.io/acme/janus-csv:1.2.0, digest: "sha256:9f2c…" }
  - name: protobuf
    source: { kind: file, reference: ./janus-protobuf.wasm }
```

On the consumer side, pass the same declarations as the SDK's `components` option (TypeScript),
`JanusOptions.withComponents` (Java), `Config::components` (Rust) or `components:` (Ruby).

### Sources

| `kind` | `reference` | Notes |
|---|---|---|
| `file` | a `.wasm` file, relative to the configuration file | |
| `oci` | `registry/repository:tag` or `@sha256:…` | `digest` pins it; `auth` gives registry credentials (`${VAR}` allowed); `signature` names the Sigstore signer to trust |
| `subprocess` | a program, run with `args` and `cwd` (no shell) | any language that speaks the component protocol over standard input and output |

### What a component may touch

A WASM component can reach nothing its declaration does not grant:

```yaml
  - name: protobuf
    source: { kind: file, reference: ./janus-protobuf.wasm }
    grants:
      fs: [{ path: protos, access: read }]     # also: env, network
    limits: { deadline-ms: 5000 }
```

A subprocess component starts with an empty environment, plus what `grants.env` lists, and is killed if
a call outlasts its deadline.

## Protobuf

Each engine release includes `janus-protobuf.wasm`, a content component for protobuf messages. A consumer
grants it the directories its `.proto` files are in, and declares a body as
`content("application/protobuf; message=.acme.Order", { ... })`. The contract records the message
descriptors, so the provider's verifier needs no `.proto` files, only the component. See the
[component's README](https://github.com/rholshausen/pact-janus/blob/main/components/protobuf/README.md).

## Distributing components

```sh
janus component push janus_csv.wasm ghcr.io/acme/janus-csv:1.2.0     # publish to an OCI registry
janus component pull ghcr.io/acme/janus-csv:1.2.0 \
  --certificate-identity-regexp '^https://github.com/acme/' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com   # fetch, check, print the pinned declaration
janus component check janus_csv.wasm conformance/                     # run its conformance cases
```

`pull` checks every byte against its digest, and verifies its Sigstore signature when asked, then prints
the declaration to paste, pinned by digest. Components are cached in `JANUS_COMPONENT_CACHE` (by default
`pact-janus/components` in your user cache directory). The registry credentials of `push` and `pull` are
`JANUS_OCI_USERNAME` and `JANUS_OCI_PASSWORD`.

## Writing a component

The [component author guide](https://github.com/rholshausen/pact-janus/blob/main/Documentation/component-author-guide.md)
is where to start: content components (a body format) and matcher components (new comparisons) are
generally available as WebAssembly components, and any component can run as a subprocess. The
[CSV component](https://github.com/rholshausen/pact-janus/tree/main/third-party/janus-csv) is a worked
example, written from the published interfaces alone.

## Pact plugins

Today's [Pact plugins](https://docs.pact.io/plugins) (protobuf and gRPC, CSV, and others) run through
`janus-plugin-bridge`, which loads a plugin as today's Pact libraries do and presents it to the engine as
a component. The bridge is released with the engine (see
[Installation](../getting-started/installation.md#the-plugin-bridge)); plugins are installed as usual,
under `PACT_PLUGIN_DIR` or `~/.pact/plugins`.

| To | Do |
|---|---|
| verify a pact that uses a plugin | put `janus-plugin-bridge` beside `janus`, or set `JANUS_PLUGIN_BRIDGE`. `janus verify` loads the bridge for each plugin a pact names |
| verify from a test | the same variable, or the verifier's `pluginBridge` (TypeScript), `withPluginBridge` (Java), `plugin_bridge` (Rust), `plugin_bridge:` (Ruby) |
| write a consumer test that uses a plugin | the Pact-compatible APIs: `usingPlugin` in `pact-janus/pact`, `usingPlugin` in `janus-facade`, `using_plugin` in `pact_janus_consumer`, `has_grpc_pact_between` and `with_plugin` in `pact_janus_facade`, with `JANUS_PLUGIN_BRIDGE` set |

A plugin's gRPC transport is supported, as a mock on the consumer side and against the provider when
verifying. An interaction whose plugin cannot be loaded fails by name, and the rest of the pact still
verifies.
