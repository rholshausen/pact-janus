# The `janus` command line

Every command's `--help`, as the binaries print it. This file is a test (`tests/cmd.rs`): when a
flag changes, so does this page, and the diff is the review.

```console
$ janus --help
Verify contracts and pacts against a provider, explain matching plans, upgrade pacts, and decide
whether a consumer can deploy

Usage: janus [OPTIONS] <COMMAND>

Commands:
  verify       Replay Janus contracts or v1-v4 pacts at a running provider
  check        Decide whether a consumer can deploy against a provider, from documents that already
               exist
  explain      Print the plan the engine will execute for one interaction
  upgrade      Convert a v1-v4 pact into a Janus contract, and say what the conversion could not
               carry
  derive       Derive a provider shape from an OpenAPI or AsyncAPI document, and say what the
               derivation could not carry
  publish      Publish Janus contracts, v1-v4 pacts or provider shapes to a Pact Broker, for a
               version of the consumer or provider they belong to
  component    Publish a WASM component to an OCI registry, fetch one and say what it is, or check
               one against its conformance cases
  completions  Print a shell completion script
  version      Print the CLI, engine and protocol versions
  help         Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Every command drives the same engine an SDK embeds. --log-level trace shows the protocol frames it
exchanges.

```

```console
$ janus verify --help
Replay Janus contracts or v1-v4 pacts at a running provider

Usage: janus verify [OPTIONS] [CONTRACT_OR_PACT]...

Arguments:
  [CONTRACT_OR_PACT]...  Janus contracts or v1-v4 pact files, or directories of them. Not with
                         --broker-url or --url

Options:
  -u, --provider-url <URL>       The base URL of the provider under test. Or --hostname and --port,
                                 as pact_verifier_cli takes it
      --config <FILE>            A verifier configuration (verifier.janus.yaml): the hooks that set
                                 up provider states or authenticate, and the components the
                                 contracts need
      --variant <ID>             Replay only this variant; repeatable. An id no document records is
                                 refused, and a run that left a variant out is reported as filtered,
                                 never as verified, and is not published
      --transport <KIND>         The transport to bind to the provider. `https`, pact_verifier_cli's
                                 spelling, is the `http` transport over TLS [env:
                                 PACT_PROVIDER_TRANSPORT] [default: http]
      --exit-on-first-error      Stop at the first failure that fails the run; what it did not reach
                                 is not run
      --unhandled-states <MODE>  A provider state no state-setup hook handles: warn and run the
                                 exchange without it, or fail the interaction without running it
                                 [default: warn] [possible values: warn, fail]
      --explain-failures         Print the executed plan for every variant that fails
  -o, --output <FORMAT>          text prints progress and a summary; json prints only the run
                                 summary document [default: text] [possible values: text, json]
  -h, --help                     Print help

Provider connection:
      --hostname <HOST>                The provider's host, when there is no --provider-url
                                       [default: localhost] [env: PACT_PROVIDER_HOSTNAME]
  -p, --port <PORT>                    The provider's port, when there is no --provider-url
                                       [default: 80, or 443 for https] [env: PACT_PROVIDER_PORT]
      --base-path <PATH>               A path to put in front of every request's path [env:
                                       PACT_PROVIDER_BASE_PATH]
  -H, --header <KEY=VALUE>             A header for every request to the provider, replacing the
                                       interaction's own of that name; repeatable
      --transports <NAME:PORT[/PATH]>  Send one kind of interaction to PORT and PATH on the provider
                                       URL's host, over plain HTTP, as pact_verifier_cli's
                                       --transports does: `http` for HTTP interactions, `message`
                                       (or `async-message`, `sync-message`, or the transport a pact
                                       names) for messages; repeatable
      --request-timeout <MS>           How long a request to the provider may take, in milliseconds
                                       [default: 5000] [env: PACT_PROVIDER_REQUEST_TIMEOUT]
      --connect-timeout <MS>           How long connecting to the provider may take, in milliseconds
      --disable-ssl-verification       Accept any certificate the provider presents
      --ca-cert <FILE>                 A PEM file of CA certificates to trust beside the system's;
                                       repeatable
      --client-cert <FILE>             A PEM certificate (or chain) to present when the provider
                                       asks for one
      --client-key <FILE>              The PEM private key of --client-cert
      --proxy <URL>                    Reach the provider through this proxy. Without it,
                                       HTTPS_PROXY, HTTP_PROXY, ALL_PROXY and NO_PROXY are read
      --no-proxy <HOSTS>               Hosts to reach directly rather than through --proxy,
                                       comma-separated, as NO_PROXY
      --http-version <VERSION>         The HTTP versions to speak to the provider: 1.1, as
                                       pact_verifier_cli does; 2 only; or negotiate, offering both
                                       over TLS [default: 1.1] [possible values: 1.1, 2, negotiate]

Loading pacts:
  -f, --file <FILE>                 A pact or contract to verify; repeatable, as the positional ones
  -d, --dir <DIR>                   A directory of pacts or contracts to verify; repeatable
      --url <URL>                   A pact to fetch by its URL, with the broker's credentials;
                                    repeatable. Its result is published when a Pact Broker served it
      --webhook-callback-url <URL>  The pact a Pact Broker webhook named: fetched by its URL, and
                                    its result published with --publish [env:
                                    PACT_WEBHOOK_CALLBACK_URL]
      --ignore-no-pacts-error       Pass, verifying nothing, when the broker selects no pacts

Provider states:
  -s, --state-change-url <URL>  Set up each interaction's provider states by POSTing them here, as
                                pact_verifier_cli does: a state-setup hook in pact-state-change
                                format [env: PACT_PROVIDER_STATE_CHANGE_URL]
      --state-change-as-query   Send each state change as query parameters instead of a body [env:
                                PACT_PROVIDER_STATE_CHANGE_AS_QUERY]
      --state-change-teardown   Also tear each interaction's provider states down after it, at the
                                same URL [env: PACT_PROVIDER_STATE_CHANGE_TEARDOWN]

Filtering interactions:
      --filter-description <REGEX>  Verify only the interactions whose description this regular
                                    expression is found in [env: PACT_DESCRIPTION]
      --filter-state <REGEX>        Verify only the interactions one of whose provider states' names
                                    this regular expression is found in [env: PACT_PROVIDER_STATE]
      --filter-no-state             Verify only the interactions with no provider state [env:
                                    PACT_PROVIDER_NO_STATE]
  -c, --filter-consumer <NAME>      Verify only this consumer's pacts and contracts; repeatable

Pact Broker:
  -b, --broker-url <URL>
          Fetch the pacts to verify from this Pact Broker instead of from files [env:
          PACT_BROKER_BASE_URL]
  -n, --provider-name <NAME>
          The provider whose pacts to fetch [env: PACT_PROVIDER_NAME]
      --consumer-version-selectors <JSON>
          A consumer version selector, as the broker reads it, in JSON; repeatable
          (https://docs.pact.io/pact_broker/advanced_topics/consumer_version_selectors)
      --consumer-version-tags <TAGS>
          Consumer version tags, comma-separated: the latest pact for each, as pact_verifier_cli
          selects them. Not with --consumer-version-selectors
      --retries <N>
          How many times a broker request is tried again when the broker is unavailable [default: 2]
          [env: PACT_BROKER_HTTP_RETRIES]
      --enable-pending
          Ask the broker which pacts are pending: their failures are reported, and do not fail the
          run. Only with --consumer-version-selectors, as with pact_verifier_cli
      --include-wip-pacts-since <DATE>
          Also verify the work-in-progress pacts published since this date (YYYY-MM-DD); they are
          pending. Only with --consumer-version-selectors, as with pact_verifier_cli
      --provider-version <VERSION>
          The provider version being verified, which --publish publishes results for
      --provider-branch <BRANCH>
          The provider version's branch, which the broker decides pending status from
      --provider-tags <TAGS>
          The provider version's tags, comma-separated
      --publish
          Publish each pact's result back to the broker it came from, with --broker-url or --url
      --build-url <URL>
          The build that ran this verification, recorded with each published result
      --user <USER>
          The broker's username, for basic authentication [env: PACT_BROKER_USERNAME] [alias:
          --broker-user]
      --password <PASSWORD>
          The broker's password, for basic authentication [env: PACT_BROKER_PASSWORD] [alias:
          --broker-password]
  -t, --token <TOKEN>
          A bearer token for the broker; used instead of --user when both are given [env:
          PACT_BROKER_TOKEN] [alias: --broker-token]

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Exit status: 0 verified, or a filtered run that nothing failed; 1 the provider failed verification,
or the run was aborted; 2 the command could not run, which includes pacts a broker or URL could not
supply.

```

```console
$ janus check --help
Decide whether a consumer can deploy against a provider, from documents that already exist

Usage: janus check [OPTIONS] <CONTRACT_OR_PACT>...

Arguments:
  <CONTRACT_OR_PACT>...  Consumer contracts or v1-v4 pacts, or directories of them

Options:
      --provider-shape <PATH>  A provider shape document, or a directory of them; repeatable
      --verification <FILE>    A run summary written by `janus verify --output json`; repeatable
      --policy <FILE>          A subsumption policy (YAML or JSON): when to warn and when to block,
                               and any exemptions
      --config <FILE>          A verifier configuration (verifier.janus.yaml) whose components to
                               load, as janus verify loads them, so their operators are compared as
                               their handshakes declare
      --on-finding <SEVERITY>  Override the policy for findings the check decided: warn reports
                               them, block also exits 1 [possible values: warn, block]
      --on-review <SEVERITY>   Override the policy for comparisons the check could not decide: warn
                               or block, as above [possible values: warn, block]
      --as-of <YYYY-MM-DD>     Judge exemption expiry against this date instead of today (UTC)
      --output <FORMAT>        text prints the report as prose; json prints the compatibility report
                               document [default: text] [possible values: text, json]
  -h, --help                   Print help

Pact Broker:
  -b, --broker-url <URL>            Fetch each provider's shape from this Pact Broker instead of
                                    from --provider-shape
      --provider-version <VERSION>  Check against the shape the provider published for this version
      --provider-branch <BRANCH>    Check against the latest shape the provider published on this
                                    branch
      --publish                     Publish each subsumption report to the broker, beside the shape
                                    it is about
  -u, --broker-username <USER>      The broker's username, for basic authentication [env:
                                    PACT_BROKER_USERNAME]
  -p, --broker-password <PASSWORD>  The broker's password, for basic authentication [env:
                                    PACT_BROKER_PASSWORD]
  -k, --broker-token <TOKEN>        A bearer token for the broker; used instead of --broker-username
                                    when both are given [env: PACT_BROKER_TOKEN]

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Exit status: 0 the consumer can deploy, possibly with warnings; 1 something blocked; 2 the command
could not run. Both severities default to warn.

This command reads documents and decides; it never contacts the provider. Verify first (janus verify
... --output json > result.json) and pass the result with --verification: a pair with no
verification result is reported as unverified, which is not a pass.

With --broker-url, each provider's shape is fetched from a Pact Broker with the janus feature, at
--provider-version or the latest on --provider-branch, in place of --provider-shape; a provider that
published none there is reported as replay-only, and a broker that stores no shapes fails the
command.

```

```console
$ janus explain --help
Print the plan the engine will execute for one interaction

Usage: janus explain [OPTIONS] <DOCUMENT>

Arguments:
  <DOCUMENT>  An interaction specification, a Janus contract, or a v1-v4 pact

Options:
      --index <N>           Which interaction of a contract or pact, counting from 0
      --description <TEXT>  Which interaction of a contract or pact, by its description: the one it
                            names exactly, or else the one whose description contains it, ignoring
                            case. Several matches are listed, with their provider states and
                            positions for --index
      --variant <ID>        Compile for this recorded variant of a Janus contract
      --spec                Read the document as an interaction specification, which cannot identify
                            itself
      --plan                Print the structured plan document (JSON) instead of the text form
      --executed <VALUES>   Run the plan against a JSON object of captured values (path to value)
                            and print the executed form. Exits 1 if the values do not match
      --config <FILE>       A verifier configuration (verifier.janus.yaml) whose components to load,
                            as janus verify loads them, so the plan is the one a run compiles
  -h, --help                Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

To see why a live verification failed, use janus verify --explain-failures instead: it prints the
executed plan against what the provider actually sent.

```

```console
$ janus upgrade --help
Convert a v1-v4 pact into a Janus contract, and say what the conversion could not carry

Usage: janus upgrade [OPTIONS] <PACT>

Arguments:
  <PACT>  The v1-v4 pact to convert

Options:
      --write <FILE>     Write the contract to this file instead of standard output
      --quiet            Do not print the findings
      --exclude-pending  Leave the pact's pending interactions out of the contract. Without it, each
                         is converted without its flag, so its failure fails the run
      --output <FORMAT>  text prints the contract, and the findings on standard error; json prints
                         one document holding both [default: text] [possible values: text, json]
  -h, --help             Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

A converted pact has one variant per interaction, because one example is one variant; growing it is
the consumer test suite's job. Verifying a pact needs no conversion: janus verify reads v1-v4 pacts
directly.

```

```console
$ janus derive --help
Derive a provider shape from an OpenAPI or AsyncAPI document, and say what the derivation could not
carry

Usage: janus derive [OPTIONS] <DOCUMENT>

Arguments:
  <DOCUMENT>  The OpenAPI 3.0 or 3.1 document, or the AsyncAPI 2.x or 3.0 one, as JSON or YAML; or a
              .proto file

Options:
      --provider <NAME>    The provider the shape is about. Without it, the document's info.title; a
                           .proto file needs it
      --message <NAME>     A message the application sends, by its full name, from a .proto file: an
                           entry for each
  -I, --import-path <DIR>  A directory the document's imports are found in, before the document's
                           own directory. Only a .proto file's imports are followed
      --base-path <PATH>   The path consumers' requests put before each of an OpenAPI document's
                           paths. Without it, the path of the servers that apply, when they agree
      --assume-non-empty   Write an array that states no minItems, or a .proto file's repeated field
                           or map, as never empty, instead of as possibly empty
      --write <FILE>       Write the shape to this file instead of standard output
      --quiet              Do not print the losses
      --output <FORMAT>    text prints the shape, and the losses on standard error; json prints one
                           document holding both [default: text] [possible values: text, json]
  -h, --help               Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

From an OpenAPI 3.0 or 3.1 document: one entry per operation and documented response status, each
selected by the operation's method, its path template and the status, so janus check matches it to
every consumer by operation. A 'default' response is not imported.

From an AsyncAPI 2.x or 3.0 document: one entry per message the application sends, and per reply it
answers a request with, each selected by the values the message, or the request, fixes on a header
or a payload member. Only a JSON body is derived.

From a .proto file: one entry per message --message names, each selected by the message type its
metadata's contentType names, its body the document the protobuf component decodes the message to.

The losses, each with a code: additional-properties-dropped, all-of-union, base-path-ambiguous,
body-not-json, bounds-dropped, cardinality-assumed, cardinality-unstated, closed-object,
content-type-unstated, default-response, discriminator-unbound, external-reference, format-dropped,
header-serialised, oneof-unexclusive, pattern-unreadable, recursion-cut, recursive-schema,
reference-unresolved, reply-unresolved, response-unreadable, schema-format-unread, schema-too-deep,
selector-ambiguous, selector-empty, unconstrained-object, undiscriminated-union, untyped-schema.

Exit status: 0 the shape was written, whatever it lost; 2 the document could not be read or is not
one janus derive reads.

```

```console
$ janus publish --help
Publish Janus contracts, v1-v4 pacts or provider shapes to a Pact Broker, for a version of the
consumer or provider they belong to

Usage: janus publish [OPTIONS] --broker-base-url <URL> <DOCUMENT>...

Arguments:
  <DOCUMENT>...  Janus contracts, v1-v4 pact files or provider shapes, or directories of them

Options:
  -a, --consumer-app-version <VERSION>  The version of the consumer the contracts belong to
      --provider-app-version <VERSION>  The version of the provider the shapes belong to
      --branch <BRANCH>                 The version's branch
  -t, --tag <TAG>                       A tag for the version; repeatable, or comma-separated
      --build-url <URL>                 The build that produced the documents
      --output <FORMAT>                 text prints what was published and the broker's notices;
                                        json prints one document [default: text] [possible values:
                                        text, json]
  -h, --help                            Print help

Pact Broker:
  -b, --broker-base-url <URL>       The Pact Broker's base URL [env: PACT_BROKER_BASE_URL]
  -u, --broker-username <USER>      The broker's username, for basic authentication [env:
                                    PACT_BROKER_USERNAME]
  -p, --broker-password <PASSWORD>  The broker's password, for basic authentication [env:
                                    PACT_BROKER_PASSWORD]
  -k, --broker-token <TOKEN>        A bearer token for the broker; used instead of --broker-username
                                    when both are given [env: PACT_BROKER_TOKEN]

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Each document is identified by what it says it is. A Janus contract is published as the broker's
'janus' specification where the broker says it stores one, and every other contract as 'pact', which
every Pact Broker accepts. Contracts from several consumers are published one consumer at a time,
each for the same version. A provider shape needs a broker with the janus feature.

Exit status: 0 published; 2 something was not published (the broker refused it or could not be
reached), or the command could not run.

```

```console
$ janus component --help
Publish a WASM component to an OCI registry, fetch one and say what it is, or check one against its
conformance cases

Usage: janus component [OPTIONS] <COMMAND>

Commands:
  push   Publish a WASM component as an OCI artifact, described by the component's own handshake
  pull   Fetch a component into the cache, check every byte, and print how to declare it, pinned
  check  Run conformance cases against a component, through the binding a run loads it with
  help   Print this message or the help of the given subcommand(s)

Options:
  -h, --help  Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Loopback registries (localhost, 127.0.0.1) are plain HTTP; everything else is HTTPS. Credentials,
when a registry wants them: JANUS_OCI_USERNAME and JANUS_OCI_PASSWORD. The cache is
JANUS_COMPONENT_CACHE, or pact-janus/components in the user cache directory.

Exit status: 0 done; 1 the artifact is not what it claims (a digest that does not match, not a Janus
component, a config that disagrees with the component), or a conformance case failed; 2 the command
could not run.

```

```console
$ janus component push --help
Publish a WASM component as an OCI artifact, described by the component's own handshake

Usage: janus component push [OPTIONS] <COMPONENT_WASM> <REFERENCE>

Arguments:
  <COMPONENT_WASM>  The component to publish
  <REFERENCE>       Where to publish it: registry/repository:tag

Options:
      --output <FORMAT>  text prints a summary and the declaration to paste; json prints one
                         document [default: text] [possible values: text, json]
  -h, --help             Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

```

```console
$ janus component pull --help
Fetch a component into the cache, check every byte, and print how to declare it, pinned

Usage: janus component pull [OPTIONS] <REFERENCE>

Arguments:
  <REFERENCE>  What to fetch: registry/repository:tag, or registry/repository@sha256:...

Options:
      --digest <sha256:...>
          The manifest digest the artifact must match
      --certificate-identity <IDENTITY>
          The identity its Sigstore signature must name; without this or a pattern, every signer
          that verifies is reported
      --certificate-identity-regexp <PATTERN>
          A regular expression the whole of the signature's identity must match
      --certificate-oidc-issuer <URL>
          The OIDC issuer that must have vouched for the signature's identity
      --trusted-root <FILE>
          A Sigstore trusted root to verify signatures against, in place of the public-good
          instance's
      --output <FORMAT>
          text prints a summary and the declaration to paste; json prints one document [default:
          text] [possible values: text, json]
  -h, --help
          Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

```

```console
$ janus component check --help
Run conformance cases against a component, through the binding a run loads it with

Usage: janus component check [OPTIONS] <COMPONENT> <CASES>...

Arguments:
  <COMPONENT>  The component to check: a .wasm file, or with --config, the name of a declared
               component
  <CASES>...   Case files, or directories holding them (every .json file beneath)

Options:
      --config <FILE>    A verifier configuration whose components list declares COMPONENT
      --output <FORMAT>  text prints each case and what it found; json prints one document [default:
                         text] [possible values: text, json]
  -h, --help             Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

Each case is a conformance case (the component interfaces' conformance-case.schema.json): calls on
the component, with what each must answer. A .wasm file is loaded with no grants, as a declaration
that names none loads it. With --config, COMPONENT names a component the configuration declares, of
any source (a file, an OCI reference, a subprocess), loaded as a run loads it.

```

```console
$ janus completions --help
Print a shell completion script

Usage: janus completions [OPTIONS] <SHELL>

Arguments:
  <SHELL>  The shell to generate the script for [possible values: bash, elvish, fish, powershell,
           zsh]

Options:
  -h, --help  Print help

Global options:
  -l, --log-level <LEVEL>  How much to log on standard error. Without it, RUST_LOG is read; the
                           default is warn [possible values: off, error, warn, info, debug, trace]
      --no-colour          Print no colour, on a terminal too (as NO_COLOR does)
      --error-chain        Print every cause of an error, not only what failed and its root cause

For example, for bash: janus completions bash > ~/.local/share/bash-completion/completions/janus

```

```console
$ janus-engine --help
The Janus engine as a subprocess: protocol frames on standard input and output, logs on standard
error. SDKs start it; RUST_LOG sets what it logs (default: info), and JANUS_LOG_FORMAT=json writes
each event as a JSON object on a line of its own.

Usage: janus-engine

Options:
  -h, --help     Print help
  -V, --version  Print version

```
