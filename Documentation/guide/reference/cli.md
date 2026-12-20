# The janus command line

`janus` drives the same engine the SDKs use. Every command takes `--help`, and the full text of every
command's help is kept, as a test, in
[`cli/tests/cmd/help.md`](https://github.com/rholshausen/pact-janus/blob/main/cli/tests/cmd/help.md).

| Command | What it does | Guide |
|---|---|---|
| `janus verify` | replay contracts or v1–v4 pacts at a running provider | [Verifying with the CLI](../provider-tests/verifying-with-the-cli.md) |
| `janus publish` | publish contracts, pacts or provider shapes to a Pact Broker | [Using a Pact Broker](../sharing/pact-broker.md) |
| `janus check` | decide whether a consumer can deploy, from contracts, shapes and results | [janus check](../sharing/janus-check.md) |
| `janus derive` | write a provider shape from an OpenAPI, AsyncAPI or `.proto` document | [Provider shapes](../sharing/provider-shapes.md) |
| `janus explain` | print the plan the engine runs for one interaction | [Debugging](../more/debugging.md) |
| `janus upgrade` | convert a v1–v4 pact into a Janus contract | [Moving from Pact](../more/moving-from-pact.md#converting-a-pact-file) |
| `janus component push\|pull\|check` | publish, fetch or test a component | [Components](../more/components-and-plugins.md) |
| `janus completions <shell>` | print a shell completion script | |
| `janus version` | print the CLI, engine and protocol versions | |

## Options every command takes

| Option | What it does |
|---|---|
| `-l, --log-level <level>` | `off`, `error`, `warn`, `info`, `debug` or `trace`. Without it, `RUST_LOG` is read; the default is `warn`. `trace` shows every message exchanged with the engine, credentials redacted |
| `--no-colour` | no colour, even on a terminal (`NO_COLOR` does the same) |
| `--error-chain` | print every cause of an error, not only what failed and its root cause |

Output is coloured on a terminal and plain everywhere else.

## Exit codes

Every command follows one rule:

| Exit | Meaning |
|---|---|
| `0` | the command did what it was asked |
| `1` | the **subject** failed: a provider failed verification, `janus check` blocked, `explain --executed` did not match, a component failed its cases |
| `2` | the command **could not run**: a usage error, an unreadable file, a broker or registry that could not be reached |

So a CI step can tell "the provider is broken" from "the job is misconfigured".

## janus verify

```text
janus verify [CONTRACT_OR_PACT]... --provider-url <URL> [OPTIONS]
janus verify --broker-url <URL> --provider-name <NAME> --provider-url <URL> [OPTIONS]
janus verify --url <PACT_URL>... --provider-url <URL> [OPTIONS]
```

| Group | Options |
|---|---|
| Run | `--config <file>`, `--variant <id>`, `--exit-on-first-error`, `--unhandled-states warn\|fail`, `--explain-failures`, `-o, --output text\|json` |
| Provider | `-u, --provider-url`, `--hostname`, `-p, --port`, `--base-path`, `-H, --header KEY=VALUE`, `--transport`, `--transports name:port[/path]`, `--request-timeout`, `--connect-timeout`, `--ca-cert`, `--client-cert`, `--client-key`, `--disable-ssl-verification`, `--proxy`, `--no-proxy`, `--http-version` |
| Pacts | positional files or directories, `-f, --file`, `-d, --dir`, `--url`, `--webhook-callback-url`, `--ignore-no-pacts-error` |
| States | `-s, --state-change-url`, `--state-change-as-query`, `--state-change-teardown` |
| Filters | `--filter-description`, `--filter-state`, `--filter-no-state`, `-c, --filter-consumer` |
| Broker | `-b, --broker-url`, `-n, --provider-name`, `--consumer-version-selectors`, `--consumer-version-tags`, `--enable-pending`, `--include-wip-pacts-since`, `--provider-version`, `--provider-branch`, `--provider-tags`, `--publish`, `--build-url`, `--user`, `--password`, `-t, --token`, `--retries` |

## janus check

```text
janus check <CONTRACT_OR_PACT>... [--provider-shape <path>]... [--verification <file>]...
            [--policy <file>] [--on-finding warn|block] [--on-review warn|block] [--as-of <date>]
            [--config <file>] [--output text|json]
            [--broker-url <url> (--provider-version <v> | --provider-branch <b>) [--publish]]
```

## janus explain

```text
janus explain <DOCUMENT> [--index N | --description <text>] [--variant <id>]
              [--spec] [--plan] [--executed <values.json>] [--config <file>]
```

`--spec` reads the document as a single interaction specification, the document an SDK builds.

## janus upgrade

```text
janus upgrade <PACT> [--write <file>] [--quiet] [--exclude-pending] [--output text|json]
```

## janus derive

```text
janus derive <openapi-or-asyncapi> [--provider <name>] [--base-path <path>] [--assume-non-empty]
             [--write <file>] [--quiet] [--output text|json]
janus derive <file.proto> --provider <name> --message <name>... [-I, --import-path <dir>]...
```

## janus publish

```text
janus publish <DOCUMENT>... --broker-base-url <url>
              [--consumer-app-version <v>] [--provider-app-version <v>]
              [--branch <b>] [-t, --tag <t>]... [--build-url <url>]
              [--broker-username <u> --broker-password <p> | --broker-token <t>]
```

## janus component

```text
janus component push <component.wasm> <registry/repository:tag>
janus component pull <reference> [--digest <sha256:...>]
                     [--certificate-identity <id> | --certificate-identity-regexp <re>]
                     [--certificate-oidc-issuer <url>] [--trusted-root <file>]
janus component check <component.wasm> <case-or-dir>...
janus component check --config verifier.janus.yaml <name> <case-or-dir>...
```
