# Hooks and verifier.janus.yaml

A **hook** is the provider's own code, run by the verifier at a fixed point of a verification run: to set
up a provider state, to get an access token, to sign a request, to produce a message. Hooks are declared in
a configuration file, conventionally `verifier.janus.yaml`, so a reviewer can read on one page everything a
verification run will do to the provider.

```sh
janus verify contracts/ --provider-url http://localhost:8080 --config verifier.janus.yaml
```

The SDKs' `Verifier` reads the same file (`config` option), and adds the handlers you write in your test
after the file's hooks.

## An example

```yaml
version: 1

hooks:
  # Once per run: get an access token every later hook can use.
  before-verification:
    - name: auth
      run: { kind: component, component: oauth2 }
      config:
        token-url: "${PROVIDER_URL}/oauth/token"
        client-id: "${CLIENT_ID}"
        client-secret: "${CLIENT_SECRET}"

  # Before each variant: the provider's existing Pact state-change endpoint, unchanged.
  state-setup:
    - name: fixtures
      run: { kind: http, url: "${PROVIDER_URL}/_pact/provider-states", format: pact-state-change }

  # Before each request: add the token, and a correlation id from a script.
  before-request:
    - name: auth
      run: { kind: component, component: oauth2 }
      config:
        token-url: "${PROVIDER_URL}/oauth/token"
        client-id: "${CLIENT_ID}"
        client-secret: "${CLIENT_SECRET}"
      changes: ["parts.request.headers"]
    - name: correlation-id
      run: { kind: script, path: ./hooks/correlation-id.js }
      config: { prefix: order-service }
      changes: ["parts.request.headers"]

  # After each variant: the same endpoint, with "action": "teardown".
  state-teardown:
    - name: fixtures
      run: { kind: http, url: "${PROVIDER_URL}/_pact/provider-states", format: pact-state-change }
```

This is the sample provider's own configuration
([`samples/order-service/verifier.janus.yaml`](https://github.com/rholshausen/pact-janus/blob/main/samples/order-service/verifier.janus.yaml)).

## The points

| Point | Runs | Can change | If it fails |
|---|---|---|---|
| `before-verification` | once, before the first exchange | nothing | the run stops |
| `state-setup` | once per provider state, before each variant | nothing | the variant fails |
| `before-request` | before each request is sent | the request (`parts.request.*`) | the variant fails |
| `produce-message` | when a message interaction needs the provider's message | the message (`parts`) | the variant fails |
| `after-response` | after each response arrives, before it is checked | nothing: it observes | the variant fails |
| `state-teardown` | once per provider state, after each variant | nothing | warns |
| `after-verification` | once, at the end | nothing | warns |

Hooks at one point run in the order they are written. What a hook may change is what its `changes` lists:
a hook without `changes` can change nothing, so the file says exactly what each hook may touch.

## A hook entry

| Member | Meaning |
|---|---|
| `name` | required; lower-case letters, digits and `-`. It names the hook in reports and errors |
| `run` | required; how it runs (below) |
| `config` | the hook's own configuration, handed to it as `config` |
| `when` | run only for some occurrences: `{ interaction: "<description>" }`, `{ state: "<state name>" }`, `{ transport: "http" }`. Exact names; all must match |
| `changes` | the paths it may change, such as `parts.request.headers` |
| `timeout-ms` | how long one call may take |
| `on-failure` | `abort-run`, `fail-exchange` or `warn`, overriding the point's default |

A state handler for one state is written with `when`:

```yaml
state-setup:
  - name: order-exists
    when: { state: "an order exists" }
    run: { kind: exec, command: ./scripts/seed-order.sh }
```

## Four ways to run a hook

### `http`: POST to an endpoint

```yaml
run: { kind: http, url: "https://…", method: POST, headers: { authorization: "Bearer ${TOKEN}" }, format: pact-state-change }
```

The verifier POSTs the hook's context to the URL and reads the result from a 2xx response; an empty body
means "ok". With `format: pact-state-change` it sends Pact's state-change document instead, and
`pact-state-change-query` sends it as query parameters. A state call is tried three times on a 5xx, 408 or
429. `client` takes the same TLS and proxy options as the provider connection.

### `script`: a few lines of JavaScript or TypeScript

```yaml
run: { kind: script, path: ./hooks/correlation-id.js }
```

The script defines `function hook(ctx)` and returns a result. It runs inside the engine, in every
environment, with no file system, network or environment of its own: everything it needs comes in `ctx`,
and `ctx.config` is the entry's `config`.

```js
function hook(ctx) {
  const headers = janus.json(ctx.parts.request.headers) || {};
  headers["x-correlation-id"] = [ctx.config.prefix + "/" + ctx.exchange.id];
  return { outcome: "ok", changes: { "parts.request.headers": janus.slot(headers) } };
}
```

`janus.json(slot)` reads a slot, `janus.slot(value)` writes one, and `janus.log(level, message)` logs. A
`.ts` file is accepted and transpiled. Each call is bounded in time and memory.

### `exec`: run a command

```yaml
run: { kind: exec, command: ./scripts/seed.sh, args: ["--fast"], cwd: ., env: { DATABASE_URL: "${DATABASE_URL}" } }
```

The command gets the context as JSON on standard input, and prints its result as JSON on standard output
(nothing at all means "ok"). A non-zero exit fails it, with the end of its standard error as the message.
Its environment is **only** what `env` lists, so it cannot pick up a credential the file does not show.

### `component`: a built-in or declared component

```yaml
run: { kind: component, component: oauth2 }
```

`oauth2` is built in: at `before-verification` it fetches a token with the client-credentials grant, and at
`before-request` it adds it as an `Authorization` header. A [declared component](../more/components-and-plugins.md)
can be a hook too.

## Results

A hook answers with an outcome:

| `outcome` | Meaning |
|---|---|
| `ok` | done; with `changes`, the new values of the paths it may change; at `state-setup`, `values` for the request |
| `unsupported` | at `state-setup`: the provider cannot reach this state (see [Provider states](provider-states.md)) |
| `failed` | it went wrong; `error.message` says why |

## Secrets and variables

`${VAR}` anywhere in the file is replaced from the environment when the file is loaded. A variable that is
not set fails the run before it starts, naming it. Relative paths (`./hooks/…`, a component's file) are
resolved against the configuration file's directory.

Hook configuration never reaches the contract or anything the run reports: events, the report, the summary
and logs show a hook's name, point and kind, never its `config`, `env` or `headers`. Credentials in the
exchange itself, such as the `Authorization` header a hook added, are redacted wherever a report would
repeat them.

## Components in the same file

The same file declares the components a run needs, under `components:`. See
[Configuration file](../reference/configuration.md) for the whole document, and
[Components and plugins](../more/components-and-plugins.md).
