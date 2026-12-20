# Environment variables

## The engine an SDK runs

| Variable | What it does |
|---|---|
| `JANUS_ENGINE` | the `janus-engine` executable to run, instead of the release the SDK is pinned to |
| `JANUS_ENGINE_CACHE` | where downloaded engines are kept; default `pact-janus/engines` in the user cache directory |
| `JANUS_ENGINE_MIRROR` | a server to download the engine from, laid out as `<mirror>/v<version>/janus-engine-<triple>` |
| `NODE_USE_ENV_PROXY` | `1` makes Node's downloads use `HTTPS_PROXY` (TypeScript SDK) |

## Logging and output

| Variable | What it does |
|---|---|
| `RUST_LOG` | the engine's log level or filter (`debug`, `pact_janus=trace`); overrides every other setting |
| `LOG_LEVEL` | the TypeScript SDK's level when `logLevel` is not given, as in pact-js |
| `JANUS_LOG_FORMAT` | `json` writes each engine log event as a JSON line |
| `NO_COLOR` | the CLI prints no colour |

## Plugins and components

| Variable | What it does |
|---|---|
| `JANUS_PLUGIN_BRIDGE` | the `janus-plugin-bridge` executable, for pacts that use Pact plugins |
| `PACT_PLUGIN_DIR` | where Pact plugins are installed, as for today's Pact libraries |
| `JANUS_COMPONENT_CACHE` | where `janus` keeps fetched components; default `pact-janus/components` in the user cache directory |
| `JANUS_OCI_USERNAME`, `JANUS_OCI_PASSWORD` | registry credentials for `janus component push` and `pull` (a run takes them from the component's `source.auth` instead) |

## janus verify

`janus verify` reads the variables today's `pact_verifier_cli` reads. An option given on the command line
wins over its variable.

| Variable | Option |
|---|---|
| `PACT_PROVIDER_HOSTNAME`, `PACT_PROVIDER_PORT`, `PACT_PROVIDER_BASE_PATH` | `--hostname`, `--port`, `--base-path` |
| `PACT_PROVIDER_TRANSPORT` | `--transport` |
| `PACT_PROVIDER_REQUEST_TIMEOUT` | `--request-timeout` |
| `PACT_PROVIDER_STATE_CHANGE_URL` | `--state-change-url` |
| `PACT_PROVIDER_STATE_CHANGE_AS_QUERY`, `PACT_PROVIDER_STATE_CHANGE_TEARDOWN` | `--state-change-as-query`, `--state-change-teardown` |
| `PACT_DESCRIPTION`, `PACT_PROVIDER_STATE`, `PACT_PROVIDER_NO_STATE` | `--filter-description`, `--filter-state`, `--filter-no-state` |
| `PACT_PROVIDER_NAME` | `--provider-name` |
| `PACT_WEBHOOK_CALLBACK_URL` | `--webhook-callback-url` |
| `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`, `NO_PROXY` | `--proxy`, `--no-proxy` |

## The Pact Broker

Read by `janus verify` and `janus publish`; `janus check` reads the credentials, and takes the URL as `--broker-url`:

| Variable | |
|---|---|
| `PACT_BROKER_BASE_URL` | the broker's URL |
| `PACT_BROKER_TOKEN` | a bearer token |
| `PACT_BROKER_USERNAME`, `PACT_BROKER_PASSWORD` | basic authentication |
| `PACT_BROKER_HTTP_RETRIES` | how many times `janus verify` retries an unavailable broker |

The SDKs' `Verifier` reads none of these: a test passes its broker settings explicitly.

## In a configuration file

`${VAR}` anywhere in [`verifier.janus.yaml`](configuration.md) is replaced from the environment when the
file is read.
