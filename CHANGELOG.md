## 0.9.3 (2026-12-23)

### Features

#### `contentType` and other type rules pass what today's verifier passes

`janus verify` decides a pact's `contentType` rule from the octets, as today's verifier does, wherever the rule is: a JSON
value (or the octets a string is the base64 of), a header, a multipart file or a whole body. Only JSON was detected, so a rule
of `image/png` or `text/plain` failed. The MIME database of the machine is not asked, so the verdict is the same on every one.

Three more kinds of rule now give today's verdict:

- `boolean` passes the JSON strings `"true"` and `"false"`.
- A number rule on a message's metadata passes a number, and **no longer passes a number written as text**.
- A number or boolean rule on a text body reads the text.

`janus upgrade` reports each `contentType` rule as `rule-narrowed`: a contract's `content-type` reads the type the content is
declared or labelled as, and detects one only where there is none.

#### A contract's `content-type` shape detects images, documents, archives, XML, HTML and text

Only JSON was detected, so a `content-type` of `image/png` passed only octets labelled `image/png`, and a pact
that `janus upgrade` converted could fail its own example. Now:

- Binary types are detected by their first bytes, and XML, HTML and plain text by their content.
- `application/octet-stream` counts as no type, so content labelled so is examined. Any other label is still
  taken at its word.
- A JSON string is also read as the octets it is the base64 of, so a member can be an `image/png`.

A message whose producer states no type is now read as a document when it is XML, and as text when it is HTML, where
each was read as octets.

`janus upgrade` says so when a pact's `contentType` rule contradicts the label the pact gives the content, because no reply
passes the converted contract.

For component authors: `content/detect` is now sent `hint`, the type being asked about. The detector of binary types is a
new built-in component, `binary`, so a declared component can no longer have that name.

#### A hook's failure is never silent

A hook that fails at `after-response` now fails its variant, as the lifecycle-hooks specification and the guide say it
does: the run passed, and only the hook's event said otherwise. **A run whose `after-response` hook has been failing
unnoticed will now fail**; `on-failure: warn` on the hook keeps it passing.

A `fail-exchange` policy where there is no exchange left to fail, at `state-teardown`, `before-verification` or
`after-verification`, is reported as a warning. So is a teardown that answers `unsupported`. The run's report said
nothing of them.

#### `janus upgrade` converts an interaction with no description

A pact with an interaction whose description is empty upgrades, where the whole pact was refused as `contract-invalid`.
The interaction is described by what it is, `GET /orders/1` or `a grpc message`, and a `description-made` finding says so.
A message producer finds a message by its description, so one that is upgraded needs the new one. Two such interactions
with the same states are numbered, as two with one description are, and a number is never one the pact already uses.

### Fixes

#### A v1–v4 rule about text passes the JSON values today's verifier passes

`janus verify` applies a pact's `regex`, `include`, `date`, `time` and `timestamp` rules to a value that is not text
as today's verifier does: to its JSON text. A `regex` of `.*` passes `null`, and a `date` of `yyyy` the number 2026, where
each failed as `Expected a string but got …`. A contract still requires text there, and `janus upgrade` reports a rule
that admitted more as `rule-narrowed`.

#### A frame too deep to read is answered under its own id

A request nested deeper than the engine reads JSON (128 levels) is answered with `malformed-frame` under the request's `id`,
where the `id` was empty. An empty one now means the `id` could not be read either, and an SDK must still not leave a
request waiting on it (engine-protocol spec §4.4): the conformance case `live/document-too-deep-to-read` holds an SDK to
that.

## 0.9.2 (2026-12-22)

### Features

#### A `produce-message` hook is told what type of message is expected

A hook's context has `interaction.pact-message.content-type`: the type a pact's message says its contents are, or a
contract's says its message is. A hook that has a message's octets and no type for them can label them with it.
Nothing changes for a hook that does not read it, and a message produced with no type is held to the same checks as
before. The SDKs' generated types for a hook's context name it.

### Fixes

#### A message's contract is the same bytes each time it is written

A contract converted from a pact's message, by `janus upgrade` or by an SDK's compatibility facade, recorded the
message's metadata in an order that changed from one run to the next, so two runs that each wrote the file
afresh wrote different files. The metadata is now recorded by name. A contract already written says the same
thing, and a test run that merges into it leaves it as it is.

#### The conformance suite has the pact gem's facade

`janus-spec.tar.gz` has eight `facade` cases for `pact-ruby`, the Ruby SDK's port of the pact gem 2.x's consumer
and provider APIs (ADR 0142, ADR 0143), and `conformance/facades.json` names it. No other SDK runs them, and the engine is
unchanged.

## 0.9.1 (2026-12-22)

### Features

#### The conformance corpus and the thinness audit take a Ruby SDK

A conformance case's `subjects` may name a Ruby file (`.rb`): an RSpec file whose examples are its tests,
each described by the case's name for it in words. The two cases with a subject per language,
`translation/regex-flags-refused` and `live/exchange-events-logged`, have one. An SDK in another language is
unaffected. `janus-spec.tar.gz` carries the new files.

`conformance/frameworks.json` names two more frameworks, `rspec` (`_spec.rb`) and `minitest` (`_test.rb`), both
Ruby's, and four framework cases have a subject for each.

`janus-sdk-gates thinness` counts Ruby's `#` and `=begin` comments as comments in a `.rb` file. It counted them
as code.

#### `janus-sdk-gates bindings` generates Ruby bindings

`janus-sdk-gates bindings generate` takes `--only ruby`. It writes the Ruby SDK's protocol bindings to
`lib/pact_janus/generated/` under `--sdk`, a file per schema set, from the same normalised schemas the other
bindings are generated from (ADR 0139). It needs no Ruby. Without `--only`, `generate` now writes all four
SDKs' bindings.

`sdks/bindings.json` names a `ruby` file for each set. A manifest that does not name one is refused.

## 0.9.0 (2026-12-21)

### Breaking Changes

#### A v4 message is held to its contents' type as metadata, as today's verifier holds it

`janus verify` passed an asynchronous message of a v4 pact that today's verifier fails, and now fails it: one
answered with no `Content-Type`, JSON included, when the pact's contents name a type its metadata does not
(`Expected '' to equal 'application/json'`). A type that is spelled otherwise, `application/xml` for
`text/xml`, fails too. Send the `Content-Type` the pact names.

A message producer in an SDK's test that gives no type is still held to its contents alone. One that gives a
type is compared as written.

A contract is verified as before, and passes an unlabelled message whose contents are detected as its type.
`janus upgrade`, and the SDKs' Pact-compatible APIs, now write a synchronous message's `contentType` pattern to
admit an empty type as well, which its pact admits. A test that adds such a message to a contract file recorded
before is refused as `contract-conflict`: delete the file, and record it again. A metadata rule on a
`contentType` the metadata does not name is reported as `rule-unmapped`.

#### A pact's reply with no `Content-Type`, or with no body, is judged as today's verifier judges it

`janus verify` passed two kinds of reply to a v1–v4 pact that today's verifier fails, and now fails them:

- **A reply with no `Content-Type`**, to a pact that names its body's type and no header, is held to the type
  its content is detected as: JSON, XML, HTML, or else `text/plain`. So an unlabelled CSV, form, YAML or
  binary reply fails, with `Expected a body of 'text/csv' but the actual content type was 'text/plain'`. Send
  the `Content-Type`.
- **An empty reply** to a text or binary body with a rule on the whole body, a `type` rule or a pattern like
  `.*`, fails: there is no body to apply the rule to.

It also passes two that it failed: a reply labelled `application/xml` for a `text/xml` body, or the reverse,
and one whose type differs from the pact's in its `+suffix` alone.

`janus upgrade`, and the SDKs' Pact-compatible APIs, write the same into a contract. The `content-type` they
add for a pact that names none is required, not `optional`, when the body's type could not be detected, so a
mock always serves it. A `type` rule on a whole text or binary body is `not-empty`. A new finding,
`empty-body-admitted`, reports a pattern that admits an empty body.

A contract these write for a pact that names no `Content-Type` is not the one an older engine wrote, since the
pattern on the header changed too. A test that adds to a contract file recorded before is refused as
`contract-conflict`: delete the file, and record it again.

#### YAML bodies are read as the document they hold

The engine has a built-in `yaml` content component, for `application/yaml`, `application/x-yaml`,
`text/yaml`, `text/x-yaml` and every `+yaml` type, in a whole body or a multipart part. A shape describes the
document's members, a mock serves it as YAML, and a failure names the member that differs. A body is one
document, read by YAML 1.2's core schema, so `no` is a string and `100.0` is a decimal. An unknown tag, a
merge key and `.inf` are read as far as they can be, with a `content-degraded` warning.

Two things to change when you move to it:

- **A contract that describes a YAML body or part as text no longer matches**, a `regex` on a `text/yaml`
  body or a `+yaml` part, say, because the body is now a document. Describe its members and record the
  contract again. For a whole body, declaring `text/plain` still reads it as text.
- **A declared component named `yaml` is refused** as `component-conflict`, since the name is now a
  built-in's. Give it another name; it is still asked before the built-in one.

A v1–v4 pact's YAML body is compared as before, as text or octets, by `janus verify` and in the contract
`janus upgrade` writes. A YAML part of a multipart body is the exception in the second: it converts with a
`body-not-parsed` finding and nothing asserted about it. A pact's body is also no longer decoded by a
component a project declares for its type, a CSV one for `text/csv`, say, which today's verifier never did.

### Fixes

#### An upgrade finding's `target` points at the interaction it is about

`janus upgrade` writes a contract's interactions in order of their description, and gave each finding the index
its interaction had in the pact. So for a pact in another order, or one with an interaction left out, `target`
named another interaction, and for a v3 message pact it named a `messages` member no contract has. It is now
the interaction's place in the contract. `path`, into the pact, was right and has not changed.

## 0.8.6 (2026-12-21)

### Fixes

#### A v1–v4 list with a matching rule is compared as today's verifier compares it

`janus verify` compared every element of a reply's list with the first element of the pact's, and applied
the rule to the list where today's verifier applies it only to the elements. It failed replies that pass
today: `["red", "blue"]` under an `equality` rule answered with the same list, `["red", 1]` under a `type`
rule answered `["blue", 2]`, an empty list with a `min` answered with fewer, and any list with a `regex`,
`include`, `number` or `date` rule on it. Each element is now compared with the pact's at its index, one past
the pact's last with its first, and a pact's empty list is checked only to be a list. A provider can also
fail where it passed, when a later element of the pact's list asks for something its first does not.

`janus upgrade`, and a compatibility facade recording a test, convert to match. An `equality` rule on a list
holds the whole list. A list whose elements differ, in kind, in members or in their rules, becomes an `array`
of the pact's length, each element by its position, with a `rule-narrowed` finding, because a shape has no
way to say "these, then any number like the first": write one example element in the pact to admit any
length. Plans may contain a new action, `legacy:for-each-by-index`.

#### A map's `eachKey` and `eachValue` rules convert together

`janus upgrade`, and a compatibility facade recording a test, converted only the first of the rules a
v1–v4 pact declares on one map. With `eachKey` and `eachValue` on the same path, as pact_consumer's
`object_matching!` writes them, the other was lost, and when it was `eachKey` nothing said so: the
contract accepted any key.

Both now convert, in either order, to one `each-entry` that holds the keys and the values, and a `min`,
`max` or `notEmpty` rule beside them becomes its bounds. A rule `each-entry` has no place for is a
`rule-unmapped` finding that names it. Upgrade a pact with such rules again to get the contract it
should have had; it can fail a provider the old one passed, as the pact itself does.

#### A list's `eachValue` and size rules convert together

`janus upgrade`, and a compatibility facade recording a test, converted an `eachValue` rule on a list only
when it was the first rule there, and then nothing beside it: a `min` after it was dropped with no finding,
and a `min` before it dropped the `eachValue`. The contract accepted lists the pact rejects.

Both now convert, in either order, to one `each-like` with the `eachValue` rule's items and the size rules'
bounds. A `notEmpty` rule on a list is now `min: 1`, where it was no bound at all. What one shape cannot say
is a `lossy` finding that names the rule: one beside `arrayContains`, the alternatives of an `OR` after the
first, and a `min`, `max` or `type` rule that holds each value to its example's kind where the `eachValue`
rule, a `regex` say, does not. Upgrade a pact with such rules again to get the contract it should have had.

## 0.8.5 (2026-12-18)

### Features

#### An absent value is one mismatch

A value that is absent is now reported as one mismatch, however many checks its shape has under it.
Before, a part, member or element left out gave one mismatch for every node of its shape: a missing
multipart part with a few members was a dozen lines saying the same thing. The mismatch kept is the
shallowest, and its new `folded` member counts the checks it stands for, which the report prints as
`(4 more checks under it failed for the same reason)`.

The verdict is unchanged, and so is the executed plan, which keeps every error. A host that counts
mismatches, or lists them, sees fewer. `folded` is an additive member of `Mismatch` (ADR 0134).

### Fixes

#### A multipart body is split at the boundary it is labelled with

A multipart body whose content type names a boundary is now split at it, whatever boundary the contract
declares. Before, a contract that named a boundary refused every arrival with another, including a
consumer's own HTTP client sending form data, and said only `incomplete multipart stream`. A body that
still does not split now says which boundary it was split at, and which its first delimiter line names.
A consumer that relies on one boundary pins it on the message's `contentType` metadata or the
`Content-Type` header (ADR 0133).

#### The conformance suite has a case for a multipart message

`live/multipart-message` records a message whose body is `multipart/form-data`, written with `content`
over the multipart component's document, and pins the bytes the test is handed and the contract the
engine writes. Every SDK runs it, and must pass it to stay conformant against this engine.
`janus-spec.tar.gz` carries the new case.

## 0.8.4 (2026-12-16)

### Features

#### The HTTP client options take `follow-redirects`

`follow-redirects: false` in the HTTP client options makes the client answer with a redirect itself
instead of following it. A pact that records a `302` then verifies against the provider's `302`. The
default is `true`, as before. pact_verifier's facade sets it for `follow_redirects: false` (ADR 0132).

#### `interaction_contents` can set a plugin's contents up as pact_consumer does

In `consumer-session/add-pact-interaction`, `interaction_contents` takes `library: pact-rust`, beside
`pact-jvm` (ADR 0131). It sets the contents up as pact_consumer's builders do:

- An HTTP part takes the contents that name it, else those that name no part. Its `Content-Type` is the
  type the step names, and its configuration is kept under the part's name.
- An asynchronous message keeps the configuration of the contents it took, and no metadata rules.
- A synchronous message's responses take the request's generators.
- A type no plugin claims is set up as each pact_consumer builder's core does.

A library that sends no `library`, or `pact-jvm`, records what it did.

#### `with_binary_body` can type a message's body without its metadata `contentType`

In `consumer-session/add-pact-interaction`, `with_binary_body` with `content_type_header: false` on a
message now types the body without writing its type into the message's metadata as `contentType`, as it
already types an HTTP body without a `Content-Type` header (ADR 0130). The default is unchanged, so a
library that does not send the argument records what it did.

The conformance suite has a new facade case, `facade/pact-rust-messages`, with a Rust subject. An SDK not
written in Rust runs the same cases as before. `janus-spec.tar.gz` carries the new files.

### Fixes

#### A message's published mismatches and a broker's refusal are reported correctly

When a verification result is published, a message mismatch's `identifier` is now the member under the
message (`$.id`), not `$$.message.body.id`. A metadata mismatch is now reported as attribute `metadata`.

A broker that refuses a request is now reported in its own words when its body is an array of messages
or a plain string, as pact_verifier reports it. Before, those words were dropped (ADR 0132).

#### The conformance suite has cases for pact_consumer's facade

`conformance/facades.json` names a third facade, `pact-rust`, shipped by the Rust SDK, and three facade
cases (`facade/pact-rust-builders`, `facade/pact-rust-patterns` and `facade/pact-rust-mock-server`) have
a `.rs` subject each (ADR 0129). An SDK that is not written in Rust runs the same cases as before.
`janus-spec.tar.gz` carries the new files.

## 0.8.3 (2026-12-16)

### Features

#### The built-in components answer `component/hello`, and `engine/hello` lists them

Each component compiled into the engine now answers `component/hello` with the handshake a WASM
component would give (ADR 0122). The engine reads everything it knows about a built-in from that
handshake, and checks it as it checks a declared component's. The built-ins are `json`, `xml`, `text`,
`form`, `multipart`, `http`, `oauth2` and `pact`, each at version 1.0.0.

`engine/hello`'s `components` capability gains `in-tree`, listing each built-in by the name, version and
interfaces its handshake declares, in name order. A host can see which components answer a requirement
without declaring them. `janus-engine.wasm` lists `http` as a matcher alone, because it has no HTTP
transport.

A `content-types` entry in a handshake may now be a structured syntax suffix pattern, such as
`application/*+json`. It matches any subtype of the type that ends in that suffix (RFC 6839).

Two behaviours change:

- The JSON component reads `application/json`, any `application/*+json` type and `application/graphql`.
  A type whose subtype only begins with `json`, such as `application/json-seq`, is no longer decoded as
  JSON.
- A declared component named `pact` is refused as `component-conflict`, because `pact` is a built-in's
  name. Before, it was refused only when it contributed generators.

#### A conformance report may name the primitives its SDK does not implement

`janus-sdk-gates conformance check` reads a report's `sdk.not-implemented`, a list of the behavioural
specification's primitive ids, and does not hold the report to a case that covers any of them (ADR 0125).
It holds the report to every other case, as before, and prints how many cases each report left out and
for which primitives. A name that is no primitive is refused. A report without the member is checked as
it always was. It is for an SDK built a side at a time: the Rust SDK names the provider side's nine
primitives until it implements them.

A conformance case's `subjects` may name a Rust test file (`.rs`), and the two cases with subjects,
`translation/regex-flags-refused` and `live/exchange-events-logged`, have one. An SDK that runs the corpus
and is not written in Rust is unaffected. `janus-spec.tar.gz` carries the new files.

#### A declared component can contribute generators and variant dimensions

A handshake that contributes `generators`, or declares an operator's `variant-facet`, now loads, where it
was refused as `component-invalid` (ADR 0119). A shape's `generator` can name a declared component's
generator. Its value is fresh each time, and the contract records the example. A value the shape does not
admit is not used.

`matcher/variant-space` is asked about each node of an operator with a facet. A point's `members` narrow
the operator, its `value` is what is served, and a verification holds the provider to the recorded point.
A variant that records a point its component no longer declares fails. The component author guide has a
section on each.

In the SDKs, the generated binding for a variant-space point has `members`.

#### A declared component can be a hook

A component a project declares may implement the `hook` interface, over the WASM binding or the
subprocess binding (ADR 0121), so a signing or authorisation hook can be versioned, pinned and signed
like any other component. A hook entry's `run: { kind: component, component: <name> }` finds it by its
name. Before, a declared component that implemented `hook` failed to load as `component-invalid`.

The engine reads what a hook component's handshake declares in `contributes.hook-points`:

- It runs the component only at the points the handshake declares. A configuration with an entry at any
  other point is refused before the run as `hook-unavailable`, whose `details` name the component and
  its points.
- It applies a change only if the handshake declares it at the point, as well as the entry listing it.
  Anything else is `hook-change-refused`.
- A handshake that implements `hook` and declares no hook point fails to load.

The built-in `oauth2` hook is held to the same rules. It runs at `before-verification` and
`before-request`, so a configuration that names it at another point is now refused, where before it was
skipped. `engine/hello` lists it among the in-tree components, and a declared component can no longer
take its name.

A component hook's call is bounded by the hook's deadline, not the component's `limits.deadline-ms`. A
call past it is reported as `timed-out`, not `errored`.

#### A pact plugin's generators are recorded in a contract

`janus upgrade` and a consumer session no longer drop a pact plugin's generators (ADR 0120). The bridge
contributes them as generators: a field-level one is `pact-plugin-<name>:generate-field` on its value,
and a content generator is `pact-plugin-<name>:generate-content` on the body. A verifier fills a
contract's request with them, and a mock fills its replies, so a field-level generator's value is fresh
in every reply too. An interaction that uses a plugin only for a generator in its response now names the
plugin.

A generator on a body carried as octets fills the whole body. A verifier now fills only the request, and
no longer reports a reply generator it could not fill.

`janus-plugin-bridge`'s handshake now lists these generators, so a contract that names them needs a
bridge from this release or later.

#### A Janus contract can have protobuf bodies, read with the descriptors the consumer recorded

A release now carries `janus-protobuf.wasm`, the protobuf content component (ADR 0123). It is listed in
`SHA256SUMS` and attested like every other file. A project declares it in its `components` as a `file`
source with that digest. It reads `application/protobuf`, `application/x-protobuf` and
`application/vnd.google.protobuf`, and the content type's `message` parameter names the message:
`application/protobuf; message=.acme.Order`. It compiles the `.proto` files under the directories its `fs`
grant names. A message decodes to the proto3 JSON mapping, with three differences: fields keep their
`.proto` names, a field with presence is a member only when it is set, and 64-bit integers are numbers.

`content/compile` may now answer `schemas`. A contract records each one once in a new top-level
`content-schemas` member, keyed by the SHA-256 of its octets, and the interaction lists those digests
in its own `content-schemas`. Every later `decode`, `encode`, `compile` and `label` call for that
interaction's slots carries them as `schemas`. A verifier therefore reads a provider's protobuf with the
consumer's descriptors and needs no `.proto` files. A digest with no value, or a value that does not
match its digest, is `contract-invalid`. A contract with no such content is written as before.

A relative `fs` grant path in a project's configuration is now resolved against the configuration file,
as a `file` source's path already is. Before, it was relative to wherever the run started.

`janus derive <file.proto> --provider <name> --message <name>... [--import-path <dir>]...` writes a
message producer's shape with one entry per named message, each selected by its metadata's
`contentType`. Its body is the shape of the document the component decodes the message to. It reports
the losses `cardinality-unstated`, `cardinality-assumed`, `oneof-unexclusive` and `recursion-cut`. An
import is found under each `--import-path` (`-I`) and then the file's own directory. The option is named
for any format that imports others, but only a `.proto` file reads it today; given with an OpenAPI or
AsyncAPI document, it is a usage error.

#### `janus-sdk-gates bindings` generates Rust bindings

`janus-sdk-gates bindings generate` takes `--only rust`. It writes the Rust SDK's protocol bindings to
`src/generated/` under `--sdk`, a module per schema set, from the same normalised schemas the TypeScript
and JVM bindings are generated from (ADR 0124). The generator, typify, is linked into the binary, so
nothing else needs installing. Without `--only`, `generate` now writes all three SDKs' bindings.

`sdks/bindings.json` names a `rust` module for each set. A manifest that does not name one is refused.

A generated Rust type keeps the members its schema does not name in a flattened `extra` map, so a
document read and written back is unchanged.

### Fixes

#### The framework cases run under Rust's `#[test]` and `#[tokio::test]`

`conformance/frameworks.json` names two Rust frameworks, `libtest` and `tokio`, and the three framework
cases that are not one framework's alone (`framework/consumer-suite`,
`framework/withheld-contract-fails-the-suite` and `framework/provider-verifies-in-a-test`) have a `.rs`
subject for each (ADR 0127). An SDK that runs the corpus and is not written in Rust runs the same cases as
before. `janus-spec.tar.gz` carries the new files.

## 0.8.2 (2026-12-01)

### Features

#### A consumer session records what a pact plugin configures

`consumer-session/add-pact-interaction` takes two more calls, `using_plugin` and `interaction_contents`,
and `consumer-session/create` takes `config.plugin-bridge` (ADR 0115). The plugin configures the
interaction, a mock compares its request body, and the contract names the plugin. When the plugin
generates a response body or a message, it is filled each time it is served.

`janus-plugin-bridge` contributes `<component>:configure-contents` for a content matcher, which the
matcher's catalogue entry names as `configure`. Use the bridge from this release.

#### `janus upgrade` converts an interaction that needs a pact plugin, and `janus verify` verifies the contract

A contract now has a form for an interaction that a pact plugin configured (ADR 0115). A body the plugin
compares is its bridge's `compare-contents` operator, and a field-level rule is its `match-field`. An
exchange over the plugin's transport (`grpc`) is recorded as its bridge drives it. Each interaction lists
its plugins and their versions in `plugins`. A plugin's configuration, such as the protobuf plugin's
descriptors, is stored once, by its digest, in the contract's new `plugin-configurations`. A
configuration that is missing or does not match its digest is `contract-invalid`.

`upgrade/pact` takes `options.plugin-bridge`, as `verification/verify` does, and `janus upgrade` finds
the bridge as `janus verify` does. Without a bridge, the interaction is still left out, and its
`interaction-dropped` finding now says why. A generator the plugin provides is dropped, with a
`generator-dropped` finding. When `verification/verify` and `verification/explain` are given
`options.plugin-bridge`, they also start a bridge for each plugin a contract names. Use the
`janus-plugin-bridge` from this release.

Credentials in a recorded exchange's metadata (`authorization`, `proxy-authorization` and `cookie`) are
redacted.

#### A pact plugin's field-level matching rule and generator are verified through janus-plugin-bridge

A v1–v4 interaction with a matching rule or request generator that a pact plugin provides at the field
level, such as pact-plugins' `creditcard` rule on `$.card.number`, is no longer refused (ADR 0113). For a
plugin of interface version 2, the bridge contributes `<component>:match-field` for each `matcher`
catalogue entry and `<component>:generate-field` for each `generator` entry, and names each as the entry's
`action` under the `pact-plugin` capability. The engine compiles a rule that a bridge provides to
`match-field` on the value at the rule's path. The action has two arguments: the pact's example, and the
rule's `name`, `values`, `mismatch-type` and slot `root`. The engine fills a plugin request generator
through `generate-field` before the request is sent. The plugin's mismatch is reported in its own words at
the value's path, as today's verifier reports it.

`details.why: rules` now refuses only an interaction whose rule or generator none of its plugins'
bridges provides, and names those rules and generators.

#### `interaction_contents` can set up a plugin's contents as pact-jvm does

In `consumer-session/add-pact-interaction`, `interaction_contents` takes `library: pact-jvm`, which sets
up what the plugin answers as pact-jvm does (ADR 0118). Each body of an HTTP interaction is then compared
with its own plugin configuration. It also takes `content_type_header`.

`using_plugin`'s `version` is now optional, and so is the second argument of `janus-plugin-bridge`. With
none, the newest installed plugin is loaded, and the contract records its version. A plugin's mock takes a
`transport-config` option. Use the bridge from this release.

#### A consumer session runs a pact plugin's own mock

`consumer-session/start-transport` starts a pact plugin's mock, such as the protobuf plugin's gRPC one,
through `janus-plugin-bridge` (ADR 0117). It is started with every variant of its kind armed at that
point, so call `serve-variant` for each one first. The plugin matches and answers its callers itself. The
first `report-variant` for a variant it serves stops the mock, and what the plugin found is the result of
every variant it served. `add-pact-interaction` takes one more call, `create_mock_server_for_transport`,
which gives an interaction its plugin's transport. Use the bridge from this release.

In the component interface, a transport kind may declare `hosts`. `transport/start` then carries
`exchanges`, and `transport/stop` answers `reply`.

#### A plugin pact could get the wrong verdict, and now gets the one today's verifier gives

**`janus verify` could give the wrong verdict on a pact that uses a plugin, including a false pass.** It
used a plugin only for an interaction whose `pluginConfiguration` named one, or that had a rule only a
plugin provides. Some plugins, such as MATT, return no configuration. The interaction's body was then
compared without the plugin, with no warning. Now a plugin the pact names also owns any body whose type
its content matcher claims, and any interaction whose `transport` is its own, as for today's verifier
(ADR 0116). `janus explain` and `janus upgrade` do the same. Verify these pacts again, and upgrade them
again if you have upgraded them.

When a plugin the pact names has no bridge, an interaction that does not say it needs a plugin is now
verified only if its body is absent, JSON, XML, a form, multipart or `text/plain`, and its transport is
HTTP or a message's. Otherwise it fails as `component-unavailable`, naming the plugin, where it used to
be compared without it.

#### A request filter can change the request a pact plugin's transport sends, and the plugin's output is in the report

A `before-request` hook on a pact plugin's transport (`grpc`) now sees the request the plugin prepared,
and can change it (ADR 0114). The request has `metadata`, `binary-metadata` and `body`, with any
`--header` already in its metadata. To verify a gRPC provider that needs a token, declare
`parts.request.metadata` in the hook's `changes`. In an SDK, declare `metadata` in the request filter's
changes. Neither SDK changes. The hook no longer sees `pact`, `key` and `provider-state`, so it can no
longer change the pact that the provider's answer is compared with.

The plugin's output lines are on the interaction's result as `output`, and in the run's report,
which `janus verify` and both SDKs print. The engine removes the colours the plugin writes them in.

A transport can declare `prepares`, and then builds its request in a call of its own, `transport/prepare`.
Its send also carries `prepared-from`, the parts the request was built from. Any transport's send can
answer with `output`. Use the `janus-plugin-bridge` from this release, not an older one.

Two fixes to redaction:

- A declared component's `credential-members` now apply when the engine has no transport of that kind
  itself. Before, they were ignored.
- When one check finds several mismatches, credentials are now replaced in each of them. Credentials are
  also replaced in the error of a transport that fails an exchange.

### Fixes

#### A body's charset is compared in any case, as today's verifier compares it

A v4 body whose type has a charset (`text/plain; charset=UTF-8`), in an interaction with no
`Content-Type` header, failed a provider that answered with the same type, unless it wrote the charset
in lower case. Today's verifier passes it, and so does `janus verify` now. `janus upgrade` writes the
check so that it accepts either case, so upgrade such a pact again. Any other parameter's value still
has to be as written.

## 0.8.1 (2026-11-27)

### Features

#### janus-plugin-bridge ships in every release

Each release now carries `janus-plugin-bridge-<triple>` for the five triples `janus-engine` is built for
(ADR 0112). The files are statically linked, listed in `SHA256SUMS` and attested like the rest, so a
release is 23 files. The bridge's version is the engine's, and it is meant to be used with the engine and
`janus` of its own release. Mixing versions is not supported while the subprocess binding is not
generally available. To verify a pact that names a pact plugin, put the bridge beside `janus`, named
`janus-plugin-bridge` (`.exe` on Windows), or set `JANUS_PLUGIN_BRIDGE` to it. Before a release is
published, its own `janus` and bridge verify a protobuf pact on Linux, macOS and Windows with no Rust
toolchain.

`janus-spec.tar.gz` gains two provider conformance cases, `provider/plugin-bridge-declared` and
`provider/plugin-bridge-as-given`, and the behavioural specification's `verify` now says how an SDK's
verifier declares the bridge. An SDK that runs its gates against this release must pass them.

#### A v1–v4 pact's plugin content is verified through janus-plugin-bridge

An interaction that needs a pact plugin is no longer always refused (ADR 0110). Given
`options.plugin-bridge` on `verification/verify` or `verification/explain` (a component declaration but
its name, saying how to start `janus-plugin-bridge`), the engine declares `pact-plugin-<name>` for each
plugin a pact's metadata names, unless `target.components` declares that name; a pact fetched from a
broker or by URL is declared for when it arrives. A body a bridged content matcher claims compiles to
its bridge's `compare-contents`, and a request body with generators is filled by its `generate-content`,
as today's verifier fills it. `janus verify` and `janus explain` set the option from `JANUS_PLUGIN_BRIDGE`,
else a `janus-plugin-bridge` beside `janus`.

An interaction no bridge can verify is refused as before, `component-unavailable` with `details.reason`
`pact-plugin`, and now `details.why`: `no-bridge`, `transport`, `rules` or `kind`. Its message says where
the bridge was looked for.

One plan node can report several mismatches: plan-grammar §2.3's `error` result may carry `mismatches`,
each a `message` and an optional `at`, and a run reports each as a mismatch of its own. The engine
protocol's `Mismatch` gains `at`, where the node located it inside the value, in its own words, and a
text report writes `<path> (<at>): <message>`. A component's result `value` tagged `base64` is now read as
octets.

#### An interaction carried over a pact plugin's transport is verified through janus-plugin-bridge

A v1–v4 interaction carried over a plugin's transport (the protobuf plugin's `grpc`) is no longer refused
(ADR 0111). The bridge contributes the transport as a kind it drives, and one `transport/send` is the whole
exchange: the plugin builds the request from the pact, calls the provider and compares its answer, and
the reply is its verdict, which the run reads through the bridge's `<component>:verdict` action and
nothing else. Each of the plugin's mismatches is reported with its path as `at`; a plugin that fails the
exchange is the send's `transport-failed`. `details.why: transport` now means a bridge that does not drive
the transport.

A `target.transports` binding may say `optional: true`. When no loaded component provides its kind it is
held rather than failing the call, and started the first time an interaction of its kind is verified if a
component loaded by then provides it, such as a fetched pact's plugin bridge. A plugin transport with no
binding of its own is started with the first binding's options, as today's verifier reaches it at the
provider's host and port. `janus verify` binds each `--transports` entry but `http`, and a `--transport`
other than `http` or `https`, optionally, so an entry for a transport no pact uses is harmless, as today.

#### A component can be a process the engine starts: the subprocess loader

`janus` and `janus-engine` now load a `subprocess` component source (component-interfaces spec §9.3,
ADR 0108), and `engine/hello` lists `subprocess` among `components.loaders`. A source is
`{ kind: subprocess, reference: <program>, args: [...], cwd: <dir> }`: the program is found on the
engine's `PATH` when it is a bare name and is a path otherwise, its arguments are passed through no
shell, and `cwd` is where it starts. A verifier configuration's loader gives a source with no `cwd`
the configuration file's directory, so relative paths among the arguments mean the same from wherever
a run starts. A declaration an SDK sends without a configuration file is read as written. `args` and
`cwd` are new in `component-config.schema.json`. A `subprocess` source with a `digest`, `auth` or
`signature` is refused.

The process starts with an empty environment plus exactly its `env` grant (and `SystemRoot` on
Windows). Every call has a deadline (`limits.deadline-ms`, 10 seconds by default, plus a poll's own
wait), after which the process is killed (`component-timeout`). A process that exits fails its calls
at once (`component-exited`). The next call starts a new process and handshakes it first, and one that
comes back as another version is `component-malformed`. Out of process the unit of recreation is the
process: the error names the transport instances that went with it as `details.instances`, and a later
call on one of them fails at once with `details.lost: true`. Content, matcher and transport interfaces
are bound; a component that implements `hook` is still refused.

`janus component check --config <file> <name> <cases>...` runs the conformance cases of a component
the configuration declares, of any source, through the binding a run loads it with.

### Fixes

#### A v1–v4 `eachValue` rule applies the rules below its values, as pact_verifier_cli 1.5.0 does

S1.1's harness now pins `pact_verifier_cli` 1.5.0, which fixes pact-reference#586 (ADR 0107,
rholshausen/pact-janus#16). A v4 `eachValue` rule on an object or an array used to hold the values to
its own rules alone. Rules written below the values were ignored: `$.chips.*.amount`,
`$.items[*].amount`, or a rule for one key such as `$.chips.main.amount`. That is how pact-js and
`pact_ffi` write a matcher nested in an `eachValueMatches` example. `janus verify` now applies them,
as today's verifier and pact-jvm do. The `eachValue` rule's own rules are merged into any rule already
written for the values (`$.items[*]`), or replace one whose `combine` is `OR`. **A pact that passed can
now fail**, at the nested rule, and its plan names the rules it now runs.

`janus upgrade` converts with the same rules, so the upgraded contract reaches the pact's verdict. A
map's `each-entry` has one shape for every value, so a rule for one key's value is converted from the
pact's first member. A rule for that member's key then holds every value, reported as `rule-narrowed`.
A rule for any other key is dropped, reported as `rule-unmapped`. A `values` map is converted the same
way.

#### The handshake schema defines the `pact-plugin` capability a plugin bridge declares

The component-interfaces handshake schema now defines `PactPluginCapability`, the `pact-plugin` member of
a handshake's `capabilities` (component-interfaces spec §9.3.1, ADR 0109). It is what
`janus-plugin-bridge`, the new bridge for today's pact-plugins (`plugin-bridge/`, staged plan S5.2c),
declares about the plugin it serves: the plugin's name, version and interface version, and every entry of
its catalogue, with the content types a content matcher claims and the action a served entry is reached
through. Its content matcher is the action `pact-plugin-<name>:compare-contents`, whose argument the spec
section describes.

Nothing the engine does changes: no engine reads the capability or declares a bridge yet (S5.2d). The
bridge is not part of a release yet (S5.2h).

## 0.8.0 (2026-11-22)

### Breaking Changes

#### A check loads the components a project declares, and compares their operators as their handshakes declare

Staged plan S5.7, ADR 0102. A third party's comparable operator is decided by a subsumption check,
where it was always a review.

- **`subsumption/check` and `broker/check-contracts` take `components`**, loaded as
  `verification/verify`'s `target.components` are. The walk runs a declared operator's own action
  against a finite provider and asks its `matcher/compare` for anything wider. A component that cannot
  be loaded is `component-unavailable`.
- **`janus check --config <file>`** reads a verifier configuration's `components`, as `janus verify` and
  `janus explain` do.
- **A declared component's comparability is read from its handshake** by the engine, whatever binding
  loaded it, and the WASM binding forwards `matcher/compare` and `matcher/prefix`.
- **Breaking for a component that declares an operator `exact` or `conservative` without contributing an
  action of the operator's name, or without implementing `matcher`**: it no longer loads, as
  `component-invalid`, since nothing could decide the operator.

#### A content component says what a value operator means for its type; plan fragments are withdrawn

Staged plan S5.4, ADR 0100 (gate F). A content component's handshake may give a `content-types` entry
`substitutions`: a value operator's name to one of the component's contributed actions, such as
`"integer": "csv:integer"`. In a slot whose declared type the component decodes, the engine compiles the
shape itself, every structure and every variant's pinning included, and emits the component's action
where the operator's core action would be, with the same children, run through `matcher/apply`. A slot
with substitutions begins with an annotation naming them, which `explain` prints. A variant is now
checked at its point whatever decodes its slot: a fragment used to check every variant against the
unpinned shape (Phase 9 finding 21).

- Only value operators can be substituted. The loader refuses a substitution for a structure, a
  modifier or `content-type`, of an action the component does not contribute, or by a component that
  does not implement `matcher`, as `component-invalid`. An operator name it does not know is ignored.
- **Breaking for a component that contributed a plan fragment**: `content/compile`'s `fragment` and
  `grammar-version` are ignored (and logged), so its slots compile with the core actions. Declare
  `substitutions` instead. `content/compile` now answers success, or fails as `compile-failed`.
- `component/hello` no longer sends `plan-grammar-versions`, and `matcher/compile` is withdrawn. The
  schema members stay, deprecated. The `grammar-skew` and `fragment-invalid` refusals are gone.
- An action is applied with the value under test and its further children's values as
  `config.arguments`, now normatively: a substituted action gets its core action's arguments, and a
  component operator's action gets its members as one argument.
- `pact_janus_kernel::plan::fragment` is gone: the grammar-version rules are `plan::versions`, and
  `plan::compile_substituted` compiles with a `SlotSubstitutions`. `CompileResult` has no fields, and
  `Resolved` has `substitutions`.

### Features

#### Provider shapes and subsumption reports go through the engine's broker client

Staged plan S4.3b, ADR 0093. The Pact Broker client publishes and fetches provider shapes and
publishes subsumption reports, against the resources the brokers' `janus` feature serves (the broker
PR series, S4.3d). It finds each resource by the link the broker's index advertises.

- `broker/publish-provider-shape` publishes one provider shape for a version of its provider, with
  the version's branch, tags and build URL, in a broker session.
- `broker/check-contracts` fetches each contract's provider shape at a provider version, or the
  latest on a provider branch, checks the pair, and with `publish-reports` publishes each report
  beside its shape, with the contract it is about. One `broker/checked` event per contract: `checked`
  with the report, `not-published`, or `failed`. It returns reports; the host decides over them with
  `subsumption/decide`. A broker that stores no shapes fails every contract by name rather than
  reporting none published.
- `broker/publish-contracts` publishes a Janus contract as `specification: "janus"` to a broker whose
  index advertises `pb:publish-janus-contracts`, and as `pact` to every other broker, as before. A
  v1–v4 pact is always `pact`. No deployed broker advertises the link yet, so what any broker
  receives today is unchanged.
- A contract sent to `broker/publish-contracts` as its text (ADR 0063) is published as the document
  the text holds. It was published as a JSON string.
- `janus publish` publishes provider shapes as well as contracts, each document identified by its
  `$format`, a shape for `--provider-app-version`. `--consumer-app-version` is needed only when there
  are contracts to publish.
- `janus check --broker-url` takes each provider's shape from a broker, at `--provider-version` or
  the latest on `--provider-branch`, in place of `--provider-shape`. `--publish` publishes the
  reports. The credentials are taken as `janus publish` takes them.

#### A component published with `wkg oci push` loads

Staged plan S5.1b, ADR 0098. The loader accepts the CNCF Wasm OCI artifact layout, which the Bytecode
Alliance's `wkg oci push` publishes, as well as Janus's own. Such an artifact is a Janus component's
when its config's `component.exports` names `pact:janus-component/pipe@1.0.0`. The config is read
before the layer is fetched, so an artifact of another component, or a WebAssembly module, is refused
as `not-a-component`, naming what it exports, without fetching it. Its config carries no name or
version, so the component's handshake alone says which it is.

- `janus component pull` names a component from its handshake, for either layout, so the declaration
  it prints for a `wkg` artifact names the component.
- `janus component push` still publishes Janus's layout, whose config names the component, and whose
  digest is the same however often the same bytes are pushed. `wkg` writes a timestamp into its
  config, so each `wkg` push is a new digest to pin.
- `pact_janus_component_host::oci::Pulled` has a `layout` (`Layout::Janus` or `Layout::Wasm`).

#### `janus component check` runs a component's conformance cases, and the built-in components have theirs

Staged plan S5.10, ADR 0105.

- **`janus component check <component.wasm> <cases>...`** loads a component as a run does, with no
  grants, and runs conformance cases against it through the WASM binding (`conformance-case.schema.json`).
  Exit 0 when every case passes, 1 when one fails or the component does not load, 2 when a case cannot be
  read. `--output json` prints one document.
- **The built-in components' conformance cases** are `corpora/components/<component>/`, for `json`,
  `text`, `form`, `xml`, `multipart` and the HTTP component's matcher, `http`. Each runs through the
  native binding and a serialising in-process one that reaches the component through frame bytes, as the
  WASM binding reaches an out-of-tree component. `janus-spec.tar.gz` carries them, and now carries the
  component-interfaces schemas too.
- **Fixed, as the corpus found them:** `decode-failed` and `unsupported-content-type` from the built-in
  content components now have category `document`, as component-interfaces spec §11.1 says (they had
  `component`). The HTTP component answers `matcher/apply` for an action it does not run with
  `unknown-action`, not `operation-unsupported`. No verdict changes: nothing dispatched on either.
- `conformance-case.schema.json`: an expected `error` needs only its `code`, and `serialising` is a known
  binding. Both loosen the schema.

#### The component interface is generally available for content and matcher components, and a component that declares what nothing calls is refused

Staged plan S5.1d, ADR 0104.

- **Generally available**: content and matcher components loaded through the WASM binding may depend on
  the WIT world, the `component/*`, `content/*` and `matcher/{apply,compare,prefix}` documents, the
  declaration, both OCI layouts, signing, and the record of what was loaded, all evolving only additively
  within component protocol v1. `Documentation/component-author-guide.md` is where an author starts.
- **A declared component whose handshake declares what no binding calls fails to load** as
  `component-invalid` (inside `component-unavailable`, `reason: load-failed`), naming what it declared:
  the `hook` interface, `transport` through the WASM binding, `generators`, or an operator's
  `variant-facet`. These loaded before and were silently never used. No component outside the
  repository declared one.

#### A contract and a verification summary name the declared components that were loaded

Staged plan S5.1a, ADR 0097. A consumer session that declared components writes them into its
contract as `metadata.components`, and a verification run that declared components lists them in its
summary as `components`. Each entry gives the `name` and `version` the component's handshake declared
and its `source`: the declaration's `kind`, an `oci` source's `reference` without its digest, and the
`digest` a declaration would pin. That is the resolved manifest digest for a registry, a tag's included,
and the SHA-256 of the bytes for a `file` source, whose path is never written. A session or run that
declared no components writes exactly what it did before, and the engine's own version is not recorded.

- A contract merged into one already written (`finalise`'s `write`) lists every component either
  writer loaded, once each, sorted by name, then version, then source.
- `pact_janus_kernel::component::Loaded` has a `fetched` member, where a loader says where it found
  the bytes, and `Resolved` a `source`. A loader that sets `fetched: None` is recorded by its source's
  kind alone.
- `pact_janus_kernel::contract::Metadata` has `components`, a list of `RecordedComponent`.

#### A content component can ask the engine to decode content of another type inside its own, and a multipart part reaches a declared component

Staged plan S5.6, ADR 0103, superseding ADR 0040 decision 3.

- **A multipart part's body is decoded and encoded through the session's content registry**, declared
  components first, where it went only to the built-in JSON, XML, text and form components. A project
  that declares a CSV component has a `text/csv` part decoded into rows a contract can shape. A mock
  serves that part as CSV, written from the part of the shape that describes it. With no component
  declared, every multipart document is what it was, and no verdict changes.
- **`content/decode` and `content/encode` results may carry `embedded`**, the slots or documents of
  another type a component needs first. The engine decodes or encodes each through the registry and
  repeats the request with `embedded` answered by id. A question carries `document: null` or
  `value: { "content": null }`, which the engine does not read. One round per request. Content more
  than eight levels deep is answered `embedding-too-deep`, and asking twice is `component-malformed`.
  An embedded document is encoded with the part of the request's `shape` at the pointer `at` gives.
- **`component/hello` now sends `capabilities: { "embedded-content": {} }`**: a component should ask
  only of an engine that sends it. Components that never ask are unchanged, and so is the WIT world.
- The native binding's `Decode`, `DecodeResult`, `Encode` and `EncodeResult` gain an `embedded` member,
  with `of` constructors. A Rust embedding that builds them by hand adds it.

#### A subsumption check no longer tries every provider-shape entry for every interaction

Staged plan S4.11, ADR 0096. Selecting the entry an interaction is checked against ran every entry's
selector plan, so a check cost interactions × entries. Each entry's selector now fixes constraints,
an `equality`'s value and a prefix a component operator declares, and an entry one of them certainly
refuses is passed over before its plan runs. The entries selected, and so every report, are the same.
A 50-interaction check against a 400-entry shape costs each interaction 269 µs where it cost 1,358 µs.

- The matcher interface has an optional `matcher/prefix` (`{ operator, node }` → `{ prefix? }`,
  component-interfaces spec §7.6), and `MatcherComponent::prefix` its native binding. The built-in HTTP
  component answers it for `http:path`.
- `subsumption/check` reads a provider shape from the frame once, rather than writing it out and
  parsing it twice. An invalid shape's error no longer gives a line and column, which pointed into
  that text.
- `pact_janus_kernel::subsumption::provider_shape_of` reads a provider shape already parsed.

#### A component's declaration can name the signer it trusts, and its Sigstore signature is verified

Staged plan S5.1c, ADR 0099. An `oci` source takes a `signature`: an `issuer` and exactly one of
`identity`, compared exactly, or `identity-pattern`, a regular expression matching the whole identity,
and optionally a `trusted-root` file. The loader then finds the Sigstore bundles attached to the
component's manifest as OCI referrers, as `cosign sign` (v3) attaches them, through the referrers API or
the referrers tag schema. It verifies them offline against the Sigstore public-good instance's trusted
root, which the engine carries, or the declared one, and loads the component only when one is from that
signer. This happens after the digest is checked and before a byte is compiled. A declaration with no
`signature` loads exactly as before.

- A load with no trusted signature fails as `component-unavailable` with `signature-missing` (nothing
  attached) or `signature-untrusted` (nothing attached is from that signer, each named with who signed
  it or why it does not verify).
- A recorded component's `source` (a contract's `metadata.components`, a verification summary's
  `components`) has `signer: { identity, issuer }` when the loader verified one.
- `janus component pull` takes `--certificate-identity`, `--certificate-identity-regexp`,
  `--certificate-oidc-issuer` and `--trusted-root`. It reports who signed the component, and prints a
  declaration naming the signer when exactly one verifies. It exits 1 when a signer it names did not
  sign.
- A pinned component whose signature verified once loads again from the cache with no request, its
  bundle verified again.
- The loader resolves a signature's `trusted-root` against the configuration file, as it resolves a
  `file` source.
- `pact_janus_kernel::component::Source` has `signature` (`SignatureTrust`), `Fetched` and
  `RecordedSource` have `signer` (`Signer`), and `WasmLoader::pull` takes a
  `pact_janus_component_host::signature::Trust` and returns the signers it verified.

#### A slot that cannot be decoded fails at the slot, a decode's losses are warnings, and encode is given the shape

Staged plan S5.3, ADR 0101. What a content component says about a body now reaches the user.

- **A body a component refuses fails once, at the body, in the component's words**: `$.response.body:
  could not be decoded as 'application/json': expected value at line 1 column 1`, with no `action`.
  No check that reads the body runs against a guess, so the mismatches that used to follow it
  (`Expected a value`, `Expected at least 1 item(s)`) are gone. Checks that read anything else, the
  status or a header, still run. An empty body is still absent, not undecodable. The verdict of every
  run is the one it was; the messages are new.
- **A content component that died decoding a reply** (trapped, timed out, exited) fails the variant
  with `component-failed`, naming `content/<type>` and the slot's `path`, as a transport's failure does.
- **New `verification/warning` codes**, before the result they qualify: `content-degraded`, a loss a
  decode reported, at its place in the reply (`target`), with the component's `degradation`; and
  `content-type-differs`, a slot a contract declares one type for that arrived labelled with another
  (`declared`, `labelled`) and was decoded as declared. Neither changes a verdict. Reports print them.
- **`content/encode` takes an optional `shape`**, the slot's shape as the interaction declares it,
  whenever the engine produced the document from one. A component writes from it only what the
  document cannot say, such as the header row of an empty CSV. Components that ignore it are unchanged.
- The golden corpus's `case.json` may name `undecodable` slots.

#### `janus-engine.wasm` records an HTTP provider's shape, and redacts HTTP's credentials

Staged plan S4.9, ADR 0094. `provider-shape-session/observe` reads an observation through what its
kind declares: which part answers, the outcome slots that keep a 404 from widening a 200, and the
credential members recorded only as present. The engine found those by asking the transport for the
kind, and the WASM component has none, so an `http` recording there was `component-unavailable`. For
the same reason, a v1–v4 pact upgraded there kept its `Authorization` and `Set-Cookie` values, which
the native engine records as `[redacted]`.

- The kernel holds what a kind declares as `KindDeclarations`, and an embedding with no transport
  for a kind can register them with `Engine::register_kind`. A transport registered for the kind
  still declares it. The kernel registers `message` itself.
- `pact_janus_component_http::kind` is the HTTP kind's declarations, built without the `transport`
  feature. `HttpTransport` answers from it, and the WASM component registers it for `http`.
- A registered kind is not a transport. `engine/hello` is unchanged, and `start-transport` for it is
  still `component-unavailable`.
- The release checks that the component records the sample provider's answers, frame for frame, as
  the native engine does, and upgrades a pact with the same redactions.

### Fixes

#### `subsumption/check` compiles each selector once per check

Staged plan S4.5, ADR 0095. A check compiled every provider-shape entry's selector again for every
interaction it tried to match. It now compiles each once per check, the first time an interaction
needs it, which makes a large contract's check about 40% faster. No verdict changes. A selector that
is not a shape document is reported once as `interaction-invalid`, where it was reported once for
every interaction that read it.

#### `janus-engine.wasm` decides shapes selected by operation, as `janus check` does

Staged plan S4.3a, ADR 0092. The engine's WASM component registered the content components and
nothing of the HTTP component, because it has no transport. A provider shape recorded or derived by
operation (ADR 0086, ADR 0088) selects with the HTTP component's `http:path`, so no entry matched,
and `subsumption/check` answered `not-checked` where `janus check` found findings. The component now
registers the HTTP component's matchers (`http:path`, `http:media-type`, `http:list`,
`http:status-class`) without the transport, so it answers every `subsumption/*` frame as the native
engine does.

- `pact_janus_component_http`'s transport is behind a default `transport` feature. Without it, the
  crate is the matcher half alone and builds for `wasm32-wasip2`.
- The release checks the component it ships against the native engine, frame for frame, under the
  `wasmtime` crate and under Ruby's `wasmtime` gem, as the Rust and Ruby Pact Brokers would host it.
  `engine/wasm/hosts/ruby/pipe.rb` is that Ruby host.

## 0.7.0 (2026-11-13)

### Breaking Changes

#### The subsumption check decides the HTTP component's operators

Staged plan S4.7, ADR 0087. `janus check` and `subsumption/check` compared every component operator as
opaque: `yes` when the two nodes were identical, a review otherwise. Now a component may declare an
operator's comparability, and the walk asks it:

- **A finite provider** (`equality`, `any-of`) against an operator declared `exact` or `conservative`
  is decided by that operator's own matcher: a recorded `Content-Type` of `application/json` against an
  upgraded pact's `http:media-type` is `yes`, where it was a review on every interaction.
- **Anything wider** is the component's `matcher/compare`. The HTTP component declares
  `http:status-class`, `http:media-type` and `http:list` `exact` and `http:path` `conservative`, and
  decides two status classes by their statuses, two media types by whether the consumer's admits the
  provider's type, and two lists by their elements.

A comparison that was a review can now be a decided finding, a `wider-values`, which `on-finding`
governs rather than `on-review`: a check that warned under `on-finding: block` may now block. The
native binding's `MatcherComponent` has `comparability` and `compare`, defaulting to opaque, so an
embedding's own matcher compiles unchanged. A declared component's operators are still opaque to
`janus check` (S5.7).

The conformance case `live/recorded-shape` records the sample provider's 404 as the provider sends it,
`{"error":"not-found"}`, and pins the shape that writes.

#### The conformance suite holds an SDK to recording a provider shape

The behavioural specification has four new primitives (staged plan S4.1, ADR 0086): `path-template`,
the HTTP component's `http:path`, and `shape-recorder`, `observe` and `finish-recording`, which record
a provider shape from the provider's own tests by the operation each test names. Seven cases cover
them: `translation/path-template`, `provider/recorder-no-call-until-observe`,
`provider/recorder-call-sequence`, `provider/recorder-description`,
`provider/recorder-description-refused`, `provider/recorder-engine-error` and `live/recorded-shape`,
which pins the shape the engine writes from the sample provider's answers. `janus-sdk-gates
conformance check` expects them in every report, so an SDK must implement recording to move to this
release.

A case may have a `recorder`, a shape recorder as data, in a `provider` or `live` case, and expect
`observed`, `written` and `shape`. The frame schema's operations name the three
`provider-shape-session/*` operations.

#### A provider shape is recorded by the operation each test names, and written by the engine's host

Staged plan S4.1, ADR 0086.

- **`observe` names an operation.** `provider-shape-session/observe` takes `operation`, shapes over the
  initiating part's slots, which become the recorded entry's `selector`, so a provider's own tests
  record a shape without knowing a consumer's words. With the initiating part in `parts`, an
  operation that does not admit it is `interaction-invalid` at `/operation`.
- **`observe` takes an arrival.** `parts` are the transport's own, a content slot's octets tagged
  `base64` and labelled with their type, and the engine decodes them through its content components.
  Only the answering part is recorded. Octets a component cannot decode are recorded as octets, with
  a `warnings` entry in the result. A plain JSON value, as before, is still read as itself.
- **`create` takes `kind`**, `http` unless given, and reads what that transport declares. An engine
  with no transport of that kind answers `component-unavailable`: an embedding that records shapes
  must register its transports, as one that serves or drives does.
- **Outcomes are kept apart.** A transport declares `outcome-slots` (component-interfaces spec §5.10),
  HTTP's the response's `status`, which an observation that names an operation writes into its
  selector. A 200 and a 404 of one operation are two entries.
- **Credentials are withheld.** A member the transport declares a credential, such as `set-cookie`,
  is recorded as `any`, never with its value.
- **`finalise` writes.** `write: { path, evidence, source }`, behind `contract-writing`, has the
  engine's host write the shape and keep each source's counts in `evidence`, so several test files,
  in sequence or in parallel workers, write the shape one session recording them all would have. The
  result has `written` beside `provider-shape`.
- **`http:path`.** The built-in HTTP component runs a new operator, `http:path`, whose member
  `template` is a path template: each `{name}` matches one or more characters that are not `/`. An
  embedding that registers the HTTP component's matcher actions (`ACTIONS`) gets it with no change.
- **Selecting.** `subsumption/check` runs a selector with the engine's matchers, so it may use
  `http:path`. When an entry naming an interaction's states and one naming none both select it, the
  one naming them is used, where the two were a tie.

#### The conformance suite holds an SDK to recording the messages a provider produces

The behavioural specification has a new primitive, `observe-message` (staged plan S4.6, ADR 0090): a
shape recorder records a message as a message producer returns one, with an operation over the
message's own `metadata` and `body`, or with a `request` over the request's, of the kind `message`.
Four cases cover it: `provider/recorder-message-frame`, `provider/recorder-message-synchronous`,
`provider/recorder-message-description-refused` and `live/recorded-message-shape`, which pins the shape
the engine writes. `janus-sdk-gates conformance check` expects them in every report, so an SDK must
implement `observe-message` to move to this release.

A case's recorder observation may be a `message`, with an optional `message-request`, in place of a
`response`.

### Features

#### `janus derive` writes a message producer's shape from an AsyncAPI document

Staged plan S4.8, ADR 0091. `janus derive` reads AsyncAPI 2.x and 3.0 documents, as JSON or YAML,
beside OpenAPI ones, and writes a `derived` provider shape that `janus check` decides message
contracts against:

- **Only what the application produces.** One entry per message it sends (3.0 `action: send`, 2.x
  `subscribe`), and per reply it answers a request with (3.0 `action: receive` with a `reply`). Each
  entry's `message` part has the message's headers as `metadata`, its content type as a `contentType`
  member there, and its JSON payload as `body`. Message traits are merged as each version says.
- **Selected by the values a message fixes.** A header or payload member whose schema allows one value
  (`const`, or an `enum` of one) is a selector member, and a reply is selected by its request's. A
  channel's address selects only where a header fixes it, so a consumer is matched by what its message
  carries, as ADR 0090 decided.
- **New loss codes**, reported as OpenAPI's are: `selector-empty` (a message fixes nothing, so only its
  description can match it), `selector-ambiguous` (two entries one message could select, which
  `janus check` chooses neither of), `content-type-unstated`, `schema-format-unread` (an Avro or
  protobuf payload, until a component reads it) and `reply-unresolved`.

An AsyncAPI document refuses `--base-path`, and AsyncAPI 1.x is refused by name.

#### `janus derive` writes a provider shape from an OpenAPI document

Staged plan S4.2, ADR 0088. `janus derive <openapi.yaml|json>` reads an OpenAPI 3.0 or 3.1 document and
writes a provider shape with provenance `derived`, which `janus check` reads like a recorded one:

- **One entry per operation and documented response status**, selected by the method, the path as an
  `http:path` template (with the `servers` path in front, or `--base-path`) and the status, so it
  matches every consumer's interaction by operation, error responses included. A range such as `4XX`
  is the statuses the operation does not document explicitly; `default` is not imported.
- **Each response's documented headers, its `Content-Type`, and its JSON body**, mapped as spike 7.3
  measured. An array that states no `minItems` admits the empty array, as JSON Schema says;
  `--assume-non-empty` writes it as never empty.
- **Every mapping that loses something is reported**, by code and JSON pointer, on stderr or with the
  shape under `--output json`: an undiscriminated union, a closed object, a dropped bound or format, a
  body that is not JSON, an unstated `minItems`, and the rest `janus derive --help` lists.

The command does not speak the engine protocol: deriving is not an engine operation. Swagger 2.0 is
refused. The sample provider has an OpenAPI document, `samples/order-service/openapi.yaml`, whose
derived shape finds everything its recorded shape finds against its consumer's pact.

#### A subsumption policy can act on where a provider shape came from

Staged plan S4.4, ADR 0089. A provider shape says how it came to exist, its `provenance` (`recorded`,
`derived`, ...), and a policy can now act on it:

- **A policy's `provenance`** names actions per provenance:
  `{ "on-finding": "block", "provenance": { "derived": { "on-finding": "warn" } } }` blocks on what the
  provider's own tests recorded and warns on what its OpenAPI document says. A provenance's own action
  beats the plain one whatever layer set either, so `janus check --on-finding block` leaves a project
  policy's derived `warn` standing.
- **An exemption's `provenance`** selects findings from shapes of that provenance only, beside
  `consumer`, `interaction` and `path`.
- **A subsumption report** records each matched interaction's `provenance`; a compatibility report
  echoes the policy's `provenance` map, gives each finding entry its `provenance`, and splits a pair's
  `subsumption-findings` and `subsumption-reviews` reasons by the action their findings resolved to,
  naming the provenances when the policy names any.

Every action still defaults to `warn`. A report written before this records no provenance, and its
findings take the plain actions and match no exemption that names one.

#### A provider shape records the messages a provider produces, and `janus check` decides message contracts by it

Staged plan S4.6, ADR 0090. A message has no request, so its operation is named by the message itself:

- **`provider-shape-session/observe` takes `kind`**, the session's when absent, so one session records
  a provider's HTTP answers and its messages into one shape. The kind `message`, which no transport
  serves, is read as `produce-message` hooks produce it: the `message` part is recorded, answering a
  synchronous message's `request`, and a body with no `content-type` is read by its metadata's
  `contentType`, else by its octets, as a verification reads a produced message. Any other kind no
  transport serves is still `component-unavailable`.
- **An observation's `operation` may name any part it carries**: an asynchronous message's own
  `metadata` or `body`, such as the queue it was published to, or a synchronous message's `request`.
  Every part it names is checked against it, and one it does not admit is `interaction-invalid` at
  `/operation`.
- **`subsumption/check` decodes a content slot a selector names** by its declared type, so a selector
  over a member of a message's body selects by the member.

`janus check` on pact-js's message example, against the shape its provider records, is matched by the
queue the consumer names and finds the empty list it never tested. The `subsumption-findings` reason
now says the provider "may produce what this consumer has not tested", where it said "responses".

## 0.6.0 (2026-11-12)

### Breaking Changes

#### v1–v4 read parameters in `Accept` and `Content-Type` only, and `janus upgrade` writes an `Accept` as a media type

Staged plan S3.4, ADR 0083.

- **A v1–v4 header with no rule is compared as today's verifier compares it.** `Accept` and
  `Content-Type` compile to `legacy:header-value`, which compares each comma-separated element with the
  one at its index, as media types where either has parameters. So `Accept: application/json,
  text/plain` now passes a reply's `application/json;q=1, text/plain`, as it does today. Every other
  header compiles to a new legacy action, `legacy:header-text`: its text, ignoring whitespace around a
  comma, a parameter compared as any other text. So `X-Params: a;b=1` now fails a reply's
  `a;b=1;c=2`, as it does today, where `janus verify` passed it.
- **`janus upgrade`** writes an `Accept` of one media type as the HTTP component's `http:media-type`,
  as it writes a `Content-Type`, so the contract passes a quality or a charset in another case that its
  pact passes. The interaction requires `http`, with a `rule-narrowed` note. The `rule-narrowed`
  judgement on headers is left only on an `Accept` of several elements, which is `http:list`; another
  header with parameters is converted with no judgement, since nothing is narrowed.
- **Plan grammar.** `legacy:header-text` is a legacy-only action taking two children, the value and the
  expected text. A plan compiled from a pact with a header other than `Accept` or `Content-Type` names
  it where it named `legacy:header-value`.

#### The conformance suite holds an SDK to `exclude`

The behavioural specification has an `exclude` primitive (staged plan S3.2, ADR 0080). On an interaction
or a message, it appends `{ when, reason }` to the document's `policy.exclude`. It writes each pair and
the reason as given, and checks nothing: the engine resolves the references when the interaction is
added. Four cases cover it: `translation/exclude-policy`, `translation/exclude-on-a-message`,
`live/exclude-removes-combination` and `live/exclude-engine-validates`. `janus-sdk-gates conformance
check` expects them in every report, so an SDK must implement `exclude` to move to this release.

A case's chain takes `exclude`, replayed after `given`, and a contract's content is compared on
`policy` as well as `states`, `parts` and `selection`. Signature roles gain `point-list`, the role of
`exclude`'s pairs.

#### A generator nothing provides is refused when the interaction is added, and the conformance suite holds an SDK to `generated`

Staged plan S3.6, ADR 0085.

- **`consumer-session/add-interaction` asks each generator its shapes name once**, on the consumer's
  side, with its node's example. A `generator` member that is not `{ name, config }`, a name no
  component provides (`no generator 'pact:Uiud'`) or a configuration its component refuses (`'Regex'
  is missing a member it needs (regex)`) is `interaction-invalid`, its problem at the node's
  `generator`, such as `/parts/response/body/members/token/generator`. Before, the mock served the
  recorded value on every exchange and said so only in its log. `janus upgrade` writes only
  generators the `pact` component provides, so no upgraded pact, and no interaction a facade
  converts, is refused by this.
- **A mock and a verifier fill a generator inside a `one-of`**, in the alternative whose discriminator
  literal the value binds. Before, nothing below a `one-of` was filled.
- **The behavioural specification has a `generated` primitive**, and six cases cover it:
  `translation/generated`, `translation/generated-optional-refused`, `translation/generated-any-of-refused`,
  `translation/generated-twice-refused`, `live/generated-engine-validates` and `live/generated-served-fresh`.
  `janus-sdk-gates conformance check` expects them in every report, so an SDK must implement `generated`
  to move to this release. A live case's exchange may say what the mock served, `expect-body`, and a
  primitive's `produces` may be a `shape-member`, a member written on the node it is given.

#### A header is a list where the contract says so, and a v1–v4 header's rule applies to each value

Staged plan S3.3, ADR 0082.

- **`http:list`.** The built-in HTTP component runs a new operator, `http:list`, whose member
  `elements` is a list's elements in order. It admits a header whose field lines, joined with commas
  and split at each comma outside a quoted string, are those elements: `a, b`, `a,b` and two field
  lines `a` and `b` all match `elements: ["a", "b"]`. An embedding that registers the HTTP component's
  matcher actions (`ACTIONS`) gets it with no change.
- **Headers are field lines.** The HTTP transport never splits a header. A served HTTP/2 or HTTP/3
  request's `Cookie` crumbs are joined into one line with `"; "`, as HTTP/1.1 sends it.
- **`janus upgrade`** writes a header v1–v4 compare as a list, with no rule, as `http:list`: a header
  `pact_models` splits (`Accept`, `Vary`, `Cache-Control`, …) or a value with a comma. A reply that
  frames the list another way now passes the contract, as it passes the pact. A header with a rule is
  an `each-like` of the rule's shape with `min: 1`, so its recorded variant space has a cardinality
  dimension, though a converted interaction still runs base-only. The `rule-narrowed` judgement on
  headers is left only for a value with parameters.
- **A v1–v4 header's rule applies to each of its values,** as today's verifier applies it, where it
  was applied to their join. `janus verify` captures a reply's header as its values, split as
  `pact_models` splits a list header, and `legacy:header-value` and `legacy:body-type` read several
  values as their join with `", "`. A plan compiled from a pact with a header rule is a
  `flow:for-each` over the header's values, behind an `expect:not-empty`.
- **A contract writes a component operator's members by name,** and each value as it arrived. An
  existing contract with an `http:media-type` or `http:status-class` node is written with that node's
  members in another order the next time it is written.
- **Conformance.** The behavioural specification has a `header-list` primitive, and three ids:
  `shape.header-list.compiled-on-the-header`, `shape.header-list.headers-only` and
  `shape.header-list.any-framing`, covered by `translation/header-list`,
  `translation/header-list-in-a-query`, `translation/header-list-in-a-body` and
  `live/header-list-any-framing`. `janus-sdk-gates conformance check` expects them in every report,
  so an SDK must implement `header-list` to move to this release. Four pinned facade contracts record
  a header rule as an `each-like`.

### Features

#### An empty list is opt-in and covers nothing inside it, an interaction carries its own sampling policy, and a provider object is split by a consumer's union

These are staged plan S3.1's decisions (gate D, ADRs 0079–0081).

- **`janus upgrade` writes a bare `type` rule on an array as `each-like` with `min: 0`.** A v1–v4 pact
  that names no length admits an empty list, and the contract now does too. The `rule-narrowed`
  finding for it is gone. pact-jvm's `eachLike` and `eachArrayLike` keep their meaning through the
  facade, so the `facade/pact-jvm-matchers-collections` conformance case now pins `min: 0` for both.
  A pact that states a `min` or a `max` converts as before.
- **A list whose `min` is 0 is exercised with an element first.** Its cardinality dimension's default
  is `min+1`, and the dimensions inside it are gated by every point with an element. The variant-space
  document writes one gate per point. Gates that name one dimension are alternatives, which no earlier
  engine wrote. The empty list is the minimal boundary variant, and it assigns nothing inside the list.
  The selection for such a list changes. A contract already recorded verifies as before, because a
  verifier replays what the contract recorded. Selections of spaces with no `min: 0` list do not change.
- **An interaction specification may carry `policy`**, a sampling-policy document, applied between the
  session's policy and the `variants` call's. Its pins' and exclusions' references are resolved at
  `add-interaction`. A reference that names nothing, a point the dimension does not have, or an
  exclusion with an empty reason is `interaction-invalid` there. The contract records `policy` on the
  interaction with full dimension ids.
- **An exclusion is reported under `exhaustive`**, with the variants it removed. Before, it was reported
  only under `t-wise`.
- **The subsumption walk splits a provider object against a consumer `one-of`.** When the provider's
  discriminator is an `equality` or an `any-of`, the object is compared once per consumer alternative
  its literals reach. A literal no alternative binds is `wider-values`. Before, any provider that bound
  more than one literal was `unknown`.

#### A consumer session can tell what its mock made of each request, as it happens

Staged plan S3.5, ADR 0084.

- **`consumer-session/create` takes `events: true`** and answers with `stream`, which `events/poll`
  drains. Each request a started transport receives is a `consumer-session/exchange` event: the
  transport instance, `status` (`matched`, `mismatched`, `undelivered`, or `unmatched` when nothing was
  armed), and the `handle` and `variant` it went to, with `mismatches`, redacted as `report-variant`'s
  are. `finalise` ends the stream with `consumer-session/finished`, without waiting for the host to
  drain it.
- **The engine's own log line drops to `debug`** for a session whose host asked for events, since the
  host says it: `request did not match the armed variant` and `inbound request arrived with nothing
  armed` are `warn` only in a session with no stream.
- A session created without `events` behaves as before. A host that asks must drain the stream: a
  thousand undrained requests stall the mock until it does.

## 0.5.0 (2026-11-09)

### Breaking Changes

#### Contracts and reports never repeat a credential

A contract the engine writes records the values of members that carry credentials as `"[redacted]"`
(a number as `0`, a boolean as `false`), and lists their paths in the interaction's new `redacted`
member (contract-file spec §5.6, ADR 0074, staged plan S2.8). Which members those are is the
transport's to declare, as `credential-members` in its contribution: the built-in HTTP transport
declares the request's `authorization`, `proxy-authorization` and `cookie` headers and the response's
`set-cookie`. Under a redacted member an `equality` becomes a `type`, so the contract says a value of
that kind was sent; patterns and bounds are kept. An interaction with no credential is written exactly
as before.

`consumer-session/create` takes `config.redaction`, `{ add, keep }`, each a list of paths
(`request.headers.x-api-key`): `add` redacts more members and `keep` records a fixed token as it is. A
path that does not parse fails the create with `malformed-frame`. `upgrade/pact` redacts the HTTP
transport's members and reports each as `value-redacted`; `add-pact-interaction` is redacted by its
session's choice.

A verifier sends what was recorded. A provider that checks credentials supplies its own with a
`before-request` hook or the HTTP transport's `headers`; a failed result names each redacted request
member no hook replaced, as `redacted`, and the report says how to supply it.

No report repeats a value found under a credential member, in the interaction, the request sent or
the reply: mismatches, `verification/executed-plan` and the plan beside it, `verification/explain`'s
`text`, `plan` and `executed`, and a consumer session's mismatches each show `[redacted]` instead.

This is `major`: a provider that relied on a contract replaying the token its consumer recorded must
now supply one, or its consumer keeps the header.

#### The conformance suite runs the test-framework integrations

The conformance suite has a `framework` category (staged plan S2.19, ADR 0078). A framework case is a
scenario an SDK's test-framework integration must pass, such as "a withheld contract fails the suite".
Its `subjects` are keyed by framework, each a test file as that framework's users write one.
`conformance/frameworks.json` names the frameworks: `jest-commonjs`, `jest-esm` and `vitest` for
TypeScript, and `junit5` and `spock` for the JVM. A case's `project` member names files the driver
writes into the subject's project before it runs.

A driver runs each subject in its language in a project of its own, through the framework's own
runner, in a process of its own, and holds every run to the case's one expectation. When the subjects
write a contract, the report carries its digest, as a live case's does. `janus-sdk-gates conformance
check` now expects every framework case with a subject in a report's language, so an SDK in either
language must run them to move to this release. An SDK in another language runs none of them. The lint
fails a framework no case names.

#### A contract's XML text is its text as written

The built-in XML component's document gives an element's `#text` as written: every text node joined,
a CDATA section as its contents and a reference as its character, nothing trimmed (component-interfaces
spec §6.1, ADR 0075, staged plan S2.10). So a contract that declares `<to>  Ada  </to>` matches only
text with that whitespace around it, and its mock serves the whitespace. An element whose text only
indents its child elements has no `#text`, so a pretty-printed body and a compact one decode alike.

Beside it, every element now has `#trimmed`, the text as today's verifier reads it: each text node
trimmed, then joined. The v1–v4 compiler compares `#trimmed`, so no pact's verdict moves, though its
plans and mismatches name `#trimmed` where they named `#text`. `janus upgrade` shapes an XML body's
text as `#trimmed` too. A contract it wrote before this release shapes `#text`, which whitespace
around a reply's text now fails: upgrade the pact again. `encode` writes `#text`, or `#trimmed` when an
element has no `#text`, and writes a CDATA section's contents as escaped text.

### Features

#### A failed test's result says when nothing called the mock

A variant whose test was reported failed, and which nothing exercised, now also carries
`exercised: false` in its `VariantResult`, from `consumer-session/report-variant` and `finalise`
alike (engine-protocol spec §8.2). The report still decides its status, `failed`, as before; the new
member says what `not-exercised` would have, so a host can print a missing request beside the test's
own error, as pact-js and pact-jvm do. Nothing else in a result changes.

The conformance suite grows a `facade` category (staged plan S2.6, ADR 0076): a case may name a
subject, a test in one language beside it, which the SDK of that language runs, and `check` holds each
report to the cases its `sdk.language` runs, the cases of the facades `conformance/facades.json` gives
it included. `janus-spec.tar.gz` carries the subjects and `facades.json`. A new conformance id,
`shape.regex.flags-refused`, has a case with a subject in each language. The behavioural
specification's `facade` arrays are gone: a facade's verdicts are its migration note's rows.

#### A multipart part's content type is its own label, and a `pact_ffi` multipart body is split at its header's boundary

A v1–v4 multipart body whose type names no `boundary`, as `pact_ffi` writes one, is split at the
boundary its `Content-Type` header names, as today's verifier splits it. `janus upgrade` and
`consumer-session/add-pact-interaction` now shape its parts, where they wrote it with
`body-not-parsed` and asserted nothing about them (staged plan S2.20, ADR 0077).

The content interface gains an optional operation, `content/label` (`{ content-type, value, at }` →
`{ media-type? }`, component-interfaces spec §6.5): what a slot's component labels a member of its
document with. The built-in multipart component answers a part's own `Content-Type` for its `body`. On
the contract path, `match:content-type` on a member of a slot reads that label first, as it reads a
whole slot's, and detects from the member only when it has none, so a `text/plain` part matches a
`content-type` of `text/plain`. An out-of-tree component that does not implement the operation answers
`operation-unsupported`, and its members are detected as before. The v1–v4 path still sniffs.

### Fixes

#### An `OR` that passes is not failed by an alternative it did not need

A v1–v4 `combine: "OR"` passed by a later alternative failed `janus verify` whenever an earlier one
failed, where today's verifier passes it: the alternative that failed was reported as a mismatch,
though the `OR` succeeded (staged plan S2.18). It is kept in the executed plan, which `explain
--executed` shows, and is no longer a mismatch; an `OR` none of whose alternatives passes still
reports each one's. The same held for an XML element's `notEmpty` rule, satisfied by the element's
text when it has no children, which now passes.

#### A rule nobody implements upgrades to an operator that fails by name

`janus upgrade` and `add-pact-interaction` write a v1–v4 rule that `pact_models` reads as a plugin's,
in a pact that names no plugin, as the `pact` component's operator of the same name, with the rule's
configuration as members: pact-jvm's `ignore-order` becomes `{ "shape": "pact:ignore-order", "min": 1,
"example": [...] }` (ADR 0073, staged plan S2.17). Nothing provides it, and no requirement is written,
so the interaction fails by name, as today's verifier and `janus verify` fail the pact, and the rest of
the contract verifies. It is reported once, as `rule-unmapped`, where the rule is. On an array it was an
`each-like` of the first element with nothing reported, which admitted replies today fails and refused
the pact's own example; on a scalar it was `equality` on the example. As one alternative of an `OR`
beside others, it is left out, since it never matches. A consumer test whose request uses pact-jvm's
`unorderedArray` is now refused by name at the mock. A pact verified as a pact is unchanged.

## 0.4.5 (2026-11-05)

### Features

#### `add-pact-interaction` takes `with_binary_body` and `with_generators`

`consumer-session/add-pact-interaction` makes two more `pact_ffi` calls (ADR 0070, staged plan S2.5b).
`with_binary_body` (`part`, `content_type?`, `body` as base64) sets a body's octets as they stand,
with no rule added and no integration JSON read from them, and a `Content-Type` header unless the
part has one or `content_type_header` is `false`. A message gets the octets' type in its metadata. `with_generators` (`part`, `generators`)
merges generators by category, as a pact writes them, as `with_matching_rules` merges rules. Both
apply to an HTTP interaction and to either kind of message, as the FFI's do. A library that builds
its own rules, as pact-jvm's DSL does, sends what it built: its example, its rules and its generators.

#### A `Content-Type` with no rule is compared as a media type in an upgraded contract

The built-in HTTP component runs `http:media-type` (ADR 0071, staged plan S2.16): a value of the
same type and subtype as its `type` member, in any case, with each of its parameters, other
parameters allowed. `janus upgrade` and `add-pact-interaction` write a `Content-Type` with no matching
rule as it, in a request, a response and a message's metadata, where they wrote `equality`, so a
reply or request that adds a charset the pact does not name passes, as it does today. Such an
interaction now requires the `http` component, which the native engines register; its finding is a
`rule-narrowed` note rather than a judgement. A pact verified as a pact is unchanged.

### Fixes

#### `integer` and `decimal` read a number's kind from how it is written

A number is an integer when it is written with no fraction or exponent and fits in a signed or
unsigned 64-bit integer, and a decimal otherwise (ADR 0072, staged plan S1.38), as today's verifiers
read a v1–v4 `integer` or `decimal` rule. `match:integer` and `match:decimal`, so the shapes
`integer` and `decimal`, now refuse `100.0` and `100` respectively, where they decided by value and
admitted them. A v1–v4 pact verifies as today's verifier verifies it, and so does the contract
`janus upgrade` writes from it, and a mock built from either accepts what today's mock does. Equality is
unchanged: `100` and `100.0` are one value. Subsumption's value membership and the provider-shape
recorder read the same classification, so a recorded `100.0` is a `decimal`. A provider whose
verification relied on the old reading, answering `100.0` to an `integer` shape, now fails it.

#### A converted interaction's body is served as it was written

An interaction from `add-pact-interaction` whose body no generator fills is served as the octets the
library wrote, as today's mocks serve it, where it was re-encoded from its document: a JSON reply
written with spaces keeps them (ADR 0066 decision 4, as amended). A body a generator fills is still
decoded, so the generator fills it fresh. An HTTP mock started on an IPv6 address answers a
`base-url` with the address in brackets, where it had none.

#### A served example's octets are octets

An example that is octets is served as those octets, where it was served as its base64 text
(staged plan S2.15). A slot whose shape's example is tagged `base64` is generated as octets, so
`serve-variant` answers a message's octets as a `base64` slot, an HTTP mock replies with them, and a
recorded variant records them as `base64`, which a verifier replays as the octets themselves. An
interaction from `add-pact-interaction` given a body no content component reads, recorded as
`base64` or as UTF-8 `text`, is served as those octets too. A generator's fresh values are still
filled everywhere else in the payload. Inside a document, such as a JSON body's member, a
`base64` example is still its base64 text, since JSON has no bytes.

## 0.4.4 (2026-11-04)

### Features

#### `add-pact-interaction` takes a consumer library's pact_ffi calls

A new operation, `consumer-session/add-pact-interaction` (ADR 0066), takes
`{ session, pact: { specification?, steps } }`: the calls a consumer library built on `pact_ffi`
makes to build one interaction, each `{ call, … }` named after the FFI function without its
`pactffi_` prefix. The engine applies them as `pact_ffi` does, integration JSON, XML builder
documents and multipart files included, then converts the interaction as `upgrade/pact` converts a
pact's, and adds it to the session. It answers `{ handle, findings? }`, the conversion's findings
pointing into the built interaction. Its one variant is `base`, pinning nothing, whatever policy is
asked for; a mock serves it the interaction's own example, and the contract records that example, as
`upgrade` does. A multipart boundary not given is derived from the part, not drawn at random. A step
the engine does not make, or cannot read, is `interaction-invalid`, pointing at `/pact/steps/<n>`.
The calls are pact-js's HTTP builders': `upon_receiving`, `given`, `given_with_params`,
`with_request`, `with_query_parameter`, `with_header_v2`, `response_status_v2`, `with_body`,
`with_binary_file`, `with_matching_rules` and `with_multipart_file_v2`.

#### `add-pact-interaction` builds messages

`consumer-session/add-pact-interaction` takes the `pact_ffi` calls pact-js's message builders make
(staged plan S2.5c). A first step `new_async_message` or `new_message` begins an asynchronous message,
and `new_sync_message_interaction` a synchronous one. `message_expects_to_receive`, `message_given`,
`message_with_contents` (its contents as `body`, text, or `contents`, base64) and
`message_with_metadata_v2` build them, and `upon_receiving`, `given`, `given_with_params`,
`with_body`, `with_binary_file` and `with_matching_rules` apply to a message as `pact_ffi`'s message
branches do. The message is converted as `upgrade/pact` converts one (ADR 0067), so `serve-variant`
with no transport started answers its example as `parts`, and the contract records what
`janus upgrade` writes from the pact the library would have written. A call for another kind of
interaction is `interaction-invalid`, pointing at it, but for `message_with_metadata_v2` on a
synchronous message, which `pact_ffi` ignores. A message body given as octets is still served as
its base64 text, until S2.15.

#### `engine/hello` declares `background`

The engine runs a mock's exchange loop, a verification run and a broker publication beside the frame
stream, on work its embedding provides (ADR 0062). `janus-engine` and `janus` provide threads, and
their hello now declares the `background` capability. The offline WASM engine provides none. It
declares no `background`, and answers `consumer-session/start-transport` and `verification/verify`
with `component-unavailable` naming `background`, where it named the transport before. Nothing an
SDK sends to `janus-engine` changes.

#### A contract crosses the engine boundary as its text

A host that declares the `contract-text` capability in its hello gets `consumer-session/finalise`'s
and `upgrade/pact`'s contract as `contract-text`: the contract's canonical bytes as a string, its
trailing LF included, in place of the `contract` document (ADR 0063, engine-protocol spec §8.9). A
host that does not declare it gets the document, as before. Wherever a request carries a contract or
a v1–v4 pact (`verification/verify`'s inline `contracts`, `upgrade/pact`'s `pact`,
`subsumption/check`'s `contract`, `broker/publish-contracts`'s `contracts`), it may now carry the
file's text, which the engine reads as it reads a file. Contract-file spec §2.4 now says how a number
and a string are written. That is what the engine already wrote, pinned by `corpora/contracts/`.

#### The engine's host writes the contract file, merging test files into one

`consumer-session/finalise` takes `write: { path, mode? }` (ADR 0065). Behind the new
`contract-writing` capability, which `janus-engine` declares, the engine writes the contract to the
absolute `path` and answers `written` in place of `contract` or `contract-text`. With `mode: "merge"`,
the default, it joins the file's interactions and the session's by identity (a description with its
states) under an exclusive lock on the file, so test files run in separate workers or processes write
one contract. An interaction recorded differently, or a file holding another consumer's or provider's
contract, is the new `contract-conflict` error, naming each interaction, and the file is left as it
was. `mode: "overwrite"` replaces the file. A withheld contract writes nothing.

Every contract's interactions are now written in identity order: by description, then by states
(contract-file spec §2.4). A contract with several interactions, recorded or upgraded, changes its bytes
once, and `janus explain --index` counts in that order.

#### A contract records messages, and a consumer session hands one to its test

A Janus contract has a message form (ADR 0067): an interaction whose `transport.mode` is `emissive`,
with a `message` part, `metadata` and `body`, and, for a synchronous message, a `request` part beside
it. `janus upgrade` converts v3 messages and v4 asynchronous and synchronous messages into it, where
it dropped them with `interaction-dropped`. Two new findings: `body-type-on-metadata`, when a
message's metadata names no `contentType` and today's type check becomes a pattern there, and
`responses-dropped`, when a synchronous message expects more than one response. A metadata
`contentType` with no rule becomes `equality`, reported as `rule-narrowed`, as a header is.

`janus verify` asks a contract's message of its `produce-message` hooks, as it asks a pact's, with
the same `pact-message` request: the description, the provider states and a synchronous message's
recorded request, without matching rules. A produced message's metadata `contentType` is read as its
body's label, else its own, else what its octets are detected as.

`consumer-session/serve-variant` for an emissive interaction, with no transport of its kind started,
answers `{ parts }`: the variant's message, every part of it, a declared body encoded and labelled.
The variant is exercised, and `report-variant` decides it. With a transport of its kind started it is
`operation-unsupported`, until delivery through a transport is built (S6.2). A passive interaction's
answer is `{}`, as before.

#### A consumer test's mock serves HTTP/2, on hyper

The HTTP transport's mock server is now hyper, on a thread and runtime of its own per mock
(ADR 0062), where it was `tiny_http`. It serves HTTP/1.1 and HTTP/2 with prior knowledge, as today's
Pact mock server does. A client that offers an upgrade is still answered over HTTP/1.1. A recorded
`Content-Length` or `Transfer-Encoding` header is no longer served: the body served decides them.
Nothing an SDK sends to `janus-engine` changes.

#### A consumer test's verdict reaches the engine: `consumer-session/report-variant`

A host reports the test's verdict on each variant once its closure ends, `passed` or `failed` with
a `reason`, and the engine answers with that variant's result: its own verdict on the exchange and
the test's together (ADR 0064, engine-protocol spec §8.2). A host learns in the test that ran a
variant that its request did not match, or that nothing exercised the mock. A report waits for an
exchange still being recorded and disarms the variant, so a later request finds nothing armed. A
reported failure withholds the contract. A variant result carries the report as `test`.

`engine/hello` declares `test-verdicts`. A host that declares it too reports every variant, and in
its sessions an exercised variant with no report is `not-reported`, an `add-interaction` the
session refused withholds the contract, and `finalise` lists the refusals as `refused`. A host that
does not declare it gets the results it got before.

#### The behavioural specification builds messages

For an SDK maintainer: the behavioural specification gains `message`, `message-contents` and
`message-request` (ADR 0068). A message is an interaction-spec document with `transport`
`{ kind: message, mode: emissive }`, its `message` part, and a synchronous message's `request` part,
each with `metadata` and `body`. A message's body always declares its type: `content`'s, else
`application/json`. `execute` of a message sends no `start-transport`, and hands the closure the
message `serve-variant` answers, its body as octets with its type and metadata, and a synchronous
message's request. Nine conformance ids, with four translation cases, three scripted cases and one
live case; the case format gains a message chain, the scripted engine's `served`, and a step's
`received`.

#### Several interactions armed at once, each for every call

A transport now holds every interaction armed on it, and an arming lasts until its variant is
reported, the handle is armed again, or the session ends (ADR 0069). Each arrival is matched against
every arming and goes to one it matches, the most specific first: the one whose match passed the most
plan actions, then the first armed. An arrival that matches none fails the arming it came closest to,
and is rejected as a mismatch is now. Every call an arming takes is one more exchange of its variant,
which fails if any of them failed. So a test that arms several interactions and then runs its client,
or calls an interaction more than once, is served as today's mock server serves it. A host that
served and called one variant at a time sees no difference, but for a second call under one variant,
which is now served where it was refused.

### Fixes

#### Arming a variant again costs what arming a small one does

`consumer-session/serve-variant` generated a variant's payload and compiled its request plan every
time it armed it, and copied both into each transport. It now does that the first time a variant is
armed, and every later arming shares it. Arming a variant of a 100 KB request went from about 20 ms
to about 22 µs, and a small one from 12 µs to 4 µs. A generator still fills a fresh value each time a
reply is served (ADR 0048), so what the mock answers and what a contract records do not change.

#### The same interaction selects its variants in the same order every run

`janus-ipog-v1` took the targets it had not yet covered in the order of a hashed set, which differs
from run to run, so an interaction with several dimensions could select its covering variants in a
different order on a different run, or in a different SDK. A contract records variants in the order
they ran, so the same consumer test could record a contract with different bytes, and a broker
would see a new version. Selection now takes the targets in the order variant-semantics spec §3.4
states. A contract recorded before this may list its covering variants in another order, once.

## 0.4.3 (2026-10-31)

### Features

#### `JANUS_LOG_FORMAT=json` writes each log event as a JSON line

With `JANUS_LOG_FORMAT=json`, `janus-engine` and `janus` write each event on standard error as one
JSON object: `timestamp`, `level` (`TRACE` to `ERROR`), `target`, and `fields`, whose `message` is the
event's message. The same events are held back as in text, credentials included. An SDK reads these
members to hand the engine's events to its own runtime's logger (ADR 0061).

## 0.4.2 (2026-10-31)

### Features

#### A test can produce a provider's messages, and a produced message is held only to a content type it has

A provider test's message producers are `produce-message` hooks it serves on its loopback endpoint,
as its state handlers are (ADR 0056). Each is named `message-<n>` and selected by its interaction's
description: `{ name, when: { interaction }, changes: ["parts"], run }`. It answers the whole
`message` part, with the body base64-encoded and labelled only when the producer gave a content type.

The engine changed in one place. A v1–v4 message whose produced metadata has no `contentType` member
at all is now read as carrying the message's own content type there: its body's label, else what its
octets are detected as. Before, it failed on the metadata's expected `contentType`. The `pact-message`
format always writes one, so nothing `janus verify` produces changes. A script or component that
produces a message with no `contentType` in its metadata now verifies where it failed.

For an SDK maintainer: the behavioural specification gains `message-producer`, with four conformance
ids, and `verify.transport-options-as-given`. A verifier's `transport` option is the HTTP transport's
options beside `base-url`. The conformance suite has three provider cases and one live case for them.

#### An SDK can verify a provider inside a test, and the engine loads a project's configuration for it

Staged plan S1.14, ADR 0055.

- **`config/load`** (engine-protocol spec §8.8): `{ path }` → `{ config }`, the project
  configuration file resolved by the loader `janus verify --config` runs. `${VAR}`s come from the
  engine process's environment, scripts are inlined and paths are made absolute. `path` must be
  absolute, or the call is `malformed-frame`.
  - It is behind a new `config-loading` capability, which `janus-engine` and `janus` declare.
  - The errors are the loader's: `hook-unresolved`, which names the `variable` or `path`, and
    `hook-config-invalid`.
  - An engine without a loader, such as the offline WASM artifact, answers `component-unavailable`
    naming `config-loader`.
  - The generated bindings gain `Load`, `LoadResult` and `ResolvedConfig`, and `config/load` joins
    the known operations. They also gain the lifecycle-hooks schemas as a new set, `hooks`
    (`HookContext`, `HookConfig`, `HookEntry`, …), which a provider SDK serves and writes.
- **The behavioural specification has a provider side:** `verifier`, `state-handler`,
  `request-filter` and `verify`, in a new `verification` category. Its schema adds a `hook-entry`
  kind to `produces`.
- **The conformance suite has a `provider` category**, and its scripted engine calls an SDK's hooks
  during a run. An SDK that implements the provider primitives must pass its 14 cases and the new
  live case.

#### A provider state no hook sets up is a warning, or a failure when the run asks

Before, a provider state that no `state-setup` hook admitted (none configured, or every one's `when`
selecting other states) ran its exchange without setup and said nothing, so a missing or misspelled
state handler went unnoticed (ADR 0058).

Now the run emits a `verification/warning` with `code: state-unhandled`, the interaction, the variant
and the `state`, before the result. The exchange still runs without setup and the verdict is
unchanged, as pact-js treats it. `janus verify` prints the warning.

`verification/verify` takes `options.unhandled-states: "fail"` to fail such a variant instead, before
its exchange, with `component-unavailable`, `details.component: hook/state-setup`,
`details.reason: state-unhandled` and `details.state`, as pact-jvm treats it.
`janus verify --unhandled-states fail` sets it.

For an SDK maintainer: the behavioural specification's `verify` result gains `warnings`, every
`verification/warning` payload in order, which the run's report says too (ADR 0059)
(`verification.verify.warnings-collected`, conformance case `provider/warnings-collected`). The
bindings' `VerifyOptions` gain `unhandled-states`.

#### The engine writes a verification run's report

A run that asks with `options.report` (ADR 0059) gets its report on its stream: a
`verification/report` event after each event worth a line, carrying `text` to print as it arrives,
and `text-segments` for a host that declared `segments`. It is the report `janus verify` printed,
laid out by the engine instead of the CLI: the start, each result with its mismatches and the hook
that failed it, warnings, broker fetches and publications, executed plans, and the summary's line.
`options.report.error-chain` says every layer of each error's chain.

Two changes to what `janus verify` prints: each result names its interaction's provider states under
it (`given …`), and a run stopped at its first failure no longer names `--exit-on-first-error`.

For an SDK maintainer: the behavioural specification's `verify` adds `report: {}` to the options
unless the caller gave `report`, and writes each report event's text to standard output, as pact-js
prints the verifier's report (`verification.verify.report-printed`, conformance case
`provider/report-printed`). An SDK no longer prints warnings itself: the report says them. The
bindings gain `Report` and the `verification/report` event kind.

### Fixes

#### A v4 `statusCode` matcher verifies, through the HTTP component's `http:status-class`

A v1–v4 pact whose response status has a `statusCode` rule failed `janus verify`, which refused the
rule. It now compiles to `http:status-class`, which the built-in HTTP component runs (ADR 0057): a
`class` (`information`, `success`, `redirect`, `client-error`, `server-error`, `non-error`, `error`)
or a list of `codes`, each as today's verifier checks it. A contract `janus upgrade` wrote with the
operator verifies too.

`janus upgrade` now writes a list of codes as `codes: [200, 204]`, where it wrote a comma-separated
`class` that nothing read.

For an SDK maintainer: `janus-engine` registers the matcher, so nothing changes for an SDK. An
embedding built on the kernel registers a matcher compiled into it with `Engine::register_matcher`;
the WASM engine has no HTTP component, and fails a plan that reaches `http:status-class` by name.

## 0.4.1 (2026-10-29)

### Features

#### A mismatch is located at the element that failed, and an absent value prints as `ABSENT`

Staged plan S1.30: what the engine reports, from the review of the CLI's output.

- **Every mismatch path is absolute.**
  - One inside a `flow:for-each` template, a `match:contains` entry or a `legacy:array-contains`
    variant is located at the element or entry it was about: `$.response.body.prices.plum`, not
    `~>.value`, and `$.request.body.animals[1].phoneNumber`, not `~>.phoneNumber`.
  - An entry's `.key` and `.value` are located at the entry's member.
  - A mismatch from an action whose value under test is itself computed, such as `expect:size` over
    `legacy:xml-children(...)` or `match:equality` over `value:upper-case(...)`, is located where that
    value came from. Until now it had no path.
  - The plan-grammar spec's §2.3 states the rule. A host that showed relative paths needs no change.
- **The executed text form writes an absent value as `ABSENT`**, and a `null` as `NULL`; both used to
  be `NULL` (plan-grammar spec §3.2). The pretty form is unchanged: no value node can be absent.
- **A container for a member no plain path segment can hold is labelled as its resolve names it**:
  `:"$['']"` and `:"$['a.b']"`, not `:"$."` and `:"$.a.b"`. A label at a slot's root is shortened as
  every other is (`:"$[0]"`, not `:"$.response.body[0]"`).
- **Messages:** "Expected an integer" and "an array", not "a integer" and "a array". A count says
  "1 item" or "2 items", and `subsumption/decide`'s report text, `filter-matches-nothing` and the pact
  plugin refusal use plurals instead of `(s)`.

#### `janus` colours its output on a terminal

Staged plan S1.31. Until now, only the plans that `explain` and `--explain-failures` print were coloured.

- **Every command's text output is coloured on a terminal**, in one palette. A pass is green, a
  failure red, and a warning yellow. A mismatch's path is blue, and a line that explains the one
  above it is dim. That covers `verify`'s result lines and summary, the page `check` prints, and
  `upgrade`'s findings. It also covers `publish`, `component push|pull`, and the `janus <command>:`
  line that says why a command stopped. `--help` uses cargo's colours.
- **Off a terminal, nothing changes.** Through a pipe, into a file, under `NO_COLOR` or with
  `--no-colour`, the output is byte-for-byte what it was. `CLICOLOR_FORCE` asks for colour anywhere,
  as before. `--output json`, contracts and completion scripts are never coloured.
- **`--no-colour` now reaches `--help` and usage errors**, which it did not before.

#### Display text can carry segments, and `janus` colours from them

Staged plan S1.34, ADR 0054.

- **The `segments` capability.** The engine now declares it in `engine/hello`. A host that declares
  it too gets each display string with a `<member>-segments` sibling: pieces whose texts, joined,
  are exactly the string, each with a `kind` such as `pass`, `fail`, `path`, `string` or `action`.
  A kind says what the piece is, never how it looks. Without the host's declaration, nothing on the
  wire changes. See engine-protocol spec §2.7 and `display.schema.json`.
- **Members that carry segments:**
  - `verification/explain`'s `text` and `executed.text`;
  - the `verification/executed-plan` event's `text`;
  - `subsumption/decide`'s `text`;
  - each mismatch's `message`, in explain's result and in `verification/interaction-result` events,
    with the values it quotes marked.
- **The bindings** gain `Segment`, `SegmentsCapability` and a typed `Mismatch` for explain's
  `executed.mismatches`.
- **`janus`** colours plans, the `check` page and the values in mismatch messages from segments,
  where it used to parse the text. Its `--output json` documents carry no segments.

#### An error carries its causes as a chain, and `janus` shows what failed and why

Staged plan S1.33, ADR 0054.

- **`EngineError` may carry `chain`**: its layers, outermost first, each `{ code?, message }` in that
  layer's own words. The first layer is the error itself and the last is its root cause.
  - `message` keeps its meaning, the complete sentence, so a host that reads only it loses nothing.
  - A component's error document may carry the same member.
  - `component-failed` writes its own layer, then the component's chain.
  - The generated bindings gain `ErrorLayer`.
- **Errors that carry a chain:**
  - a request the HTTP transport could not send;
  - a broker that could not be reached, refused a request, or answered with something that is not JSON;
  - an `http` hook that got no answer or a non-2xx one;
  - an `exec` hook that could not start or exited non-zero.

  A failing `exec` hook's message now ends with the last line it wrote to stderr, which used to
  appear only in `details`.
- **`janus` prints an error as what failed and its root cause:** the innermost layer with a code,
  then a `caused by:` line. Use `--error-chain`, a global option, to print every layer.
- **Wording.** A broker's retry-after note now comes before the broker's own explanation. A
  configuration file that cannot be read no longer says `(os error 2)`.

#### `janus explain --description` chooses an interaction by its description

Staged plan S1.32. Until now `explain` took the interaction only by its position, `--index`. In a large
pact, that meant counting interactions or trying one index after another.

- **`--description <TEXT>`** chooses the interaction whose description is exactly the text, or else the
  one whose description contains it, ignoring case. An exact match wins, so a description that is the
  start of another's can still be chosen.
- **Several matches, or none, is a usage error (exit 2)** that lists the candidates. Each line gives the
  position `--index` takes, the description and the provider states, which tell apart interactions a
  pact describes alike.
- It cannot be combined with `--index` or `--spec`.

#### A run that ended early counts what it did not reach, and errors say why in their message

The second part of staged plan S1.29's review of the CLI's output.

- **`variants.not-run`.** The summary of a run that `stop-on-first-failure` stopped, or that a hook
  aborted, now counts in `variants.not-run` the recorded variants it did not reach. No other tally
  counts them, and `total` is unchanged. Until now, a stopped run did not say how much it left, and an
  aborted run said it only in the hook report, which a run with no hooks does not have.
- **Messages carry what a person needs, so a host can show the message alone:**
  - `variant-not-found` from `verification/verify` names the ids the documents do record ("…; they
    record 'base'").
  - An `http` hook whose endpoint answers with an error status quotes up to 200 characters of the body
    in its `hook-http-failed` message. The details still carry the whole excerpt.
  - The excerpt no longer drops the body's last character.
- **Shorter error chains:**
  - The engine's HTTP client leaves out the layers that only name a library ("error sending request",
    "client error (Connect)", "tcp connect error") and the platform's `(os error N)`, so a refused
    connection reads `could not connect: Connection refused`.
  - `broker-unreachable`'s message is the request and its cause, without "the Pact Broker could not be
    reached", which was wrong for a pact fetched by its URL.
  - The OCI loader and the oauth2 component say "could not reach the registry" and "could not connect"
    instead of ureq's `io:`.
  - A registry that wants credentials nobody declared says so in words.

`janus verify` follows:
- **Exit status:** a run the engine ends before it verifies anything exits 2, with the reason on
  standard error. That covers a broker or URL it could not fetch from, no pacts selected, and a variant
  nothing records. It used to exit 1, as `pact_verifier_cli` does.
- **Errors:**
  - An error's `details` are no longer printed as raw JSON.
  - A component's failure leads with the component's own code (`transport-failed: GET …`).
  - A hook that fails an exchange is printed once, under the result it failed.
- **Results and summary:**
  - A v1–v4 pact's results no longer end in `[base]`.
  - The summary leaves out tallies that are zero, apart from verified and failed, uses plurals, and
    counts what a stopped run did not reach: `FAILED: 0 verified, 1 failed, 1 not run (2 interactions)`.
- **Smaller fixes:**
  - File errors drop `(os error N)`.
  - A file that is not JSON says so.
  - `component pull` puts its code first.
  - `explain --index first` says it wants a whole number.

### Fixes

#### Documents that are not what they claim are refused, and `janus` says which file

The first fixes of staged plan S1.29's review of the CLI's output.

- **`upgrade/pact` refuses a document that is not a pact.** A document without `consumer` and
  `provider` objects and an `interactions` or `messages` array used to become an empty contract, reported
  as an exact conversion. It is now `contract-invalid`, with a problem at the empty pointer. The same
  check now covers `verification/explain`'s v1–v4 path.
- **`verification/explain` refuses a variant the interaction does not record**, as `variant-not-found`
  with the `recorded` ids in its details, as a run does (ADR 0041). For a v1–v4 interaction, which
  records only `base`, any other id used to be ignored. For a contract it used to be `malformed-frame`.
- **Messages.** A source document that is not readable is `contract-invalid` with "the document is not a
  contract or pact this engine can read". It used to say "the session's interactions cannot produce a
  valid contract", which is `consumer-session/finalise`'s message. A source that is neither a contract nor a pact
  is now "neither a Janus contract nor a v1–v4 pact". The codes and details are unchanged.

`janus` follows:
- An error about one of `verify`'s files names that file, and its positions are within it.
- `--provider-url`, `--broker-url`, `--url`, `--webhook-callback-url`, `--state-change-url` and
  `publish --broker-base-url` must be URLs with a host, checked as the command line is read.
- `explain --index` past the last interaction is a usage error, and `--spec` is suggested only for a
  document the engine could not identify.
- `publish` no longer says a broker it never reached "did not accept" the contracts.
- `pact_models`' warnings about a pact with no metadata are no longer logged by default.
- `--log-level trace` no longer makes loading a WASM component take seconds: the compiler's own
  `trace` is held back, as the HTTP libraries' is.
- The help now says `trace`, not `debug`, shows the protocol frames.

#### `janus --help` names pact_verifier_cli, and groups the global options

The last part of staged plan S1.29's review of the CLI's output, all in `--help`.

- Where an option behaves as today's verifier's does, the help names it: `pact_verifier_cli`.
- `--log-level` and `--no-colour` are listed under "Global options" in every command's help, not
  among the command's own options.
- Every option read from the environment is shown as `[env: NAME]`. Its value is never shown: help
  printed whatever the environment held, credentials aside, so its output depended on the shell.

#### The engine moves to wasmtime 50 and rquickjs 0.14

Dependency updates with nothing for a host to change; what each one could change is below.

- **Scripted hooks run on QuickJS-ng 0.16.2** (rquickjs 0.14), up from 0.8.0. The script API, its
  interruption at a deadline and its memory and stack bounds are unchanged, and every hook test
  passes, but a script that leans on an engine quirk may behave differently.
- **Out-of-tree WASM components load under wasmtime 50**, up from 47. A component's `fs` grant
  allows what it did: `read-write` is every operation, anything else is read-only. Components built
  with an older wit-bindgen still load.
- The WASM engine is built with wit-bindgen 0.63, and the engine's own base64, sha2 and jsonschema
  move to their current versions. A component digest is still `sha256:` and 64 lowercase hex digits.

## 0.4.0 (2026-10-25)

### Breaking Changes

#### A filtered run is reported as `filtered`, never `verified`, and is not published

`verification/verify`'s `options.variants` (or `options.variant`) narrows a run to some recorded variants.
Until now, such a run reported `status: verified` whenever nothing failed, even when the filter named an id
no document records and nothing was replayed at all. With `options.publish`, every pact it fetched was then
published to the broker as a success (ADR 0041).

- **A filter naming an id no document records is refused.** It fails with `variant-not-found` (category
  `session`). `details.variant` is the first unknown id and `details.recorded` lists the ids the documents
  do record. For an inline source, `verify` answers with the error. For a `broker` source, the run ends
  right after `verification/fetched` with `status: failed` and the error, and nothing runs or is
  published. An empty `variants` list is `malformed-frame`.
- **A run is filtered when its filter left out at least one recorded variant**, not merely when it was
  given one. A filter that admits everything (for example `base`, over v1–v4 pacts) leaves a whole run.
- **A filtered run that nothing failed has `status: filtered`.** Each `pairs` entry can now be `filtered`
  too, after `failed` and `incomplete`. A host that reads a run's status must treat `filtered` as "not
  verified, not failed". The summary's and `verification/started`'s `filtered` member keeps its place,
  with this meaning.
- **A pact the filter narrowed is not published.** Its `verification/published` event and `publication`
  entry have `outcome: skipped` and `reason: filtered`. A pact the filter did not narrow is published as
  before.
- **`subsumption/decide` raises `verification-filtered` per pair**, from the pair's `filtered` status. It
  no longer raises it for every pair of a run that narrowed only one of them.

`janus verify --variant` follows. An id no document records exits 2. A filtered run prints `FILTERED:` and
exits 0, since it did what it was asked. `pact_verifier_cli` passes a filter that matches nothing and
publishes a narrowed pact, and pact-jvm skips publishing it; Janus refuses the first and skips the second.

#### Message pacts are verified

- **Breaking: a v1–v4 message interaction is verified** where it was skipped. A v3 message, and a v4
  asynchronous or synchronous message, is asked of the provider by the run's `produce-message` hooks,
  which produce a `message` part (`metadata` and `body` slots), and compared with the message the
  pact expects as today's verifier compares one (ADR 0046). A message pact whose run used to report
  `verified` with nothing verified now fails unless the provider produces its messages.
- **When no hook produces a message**, the variant fails as `component-unavailable` with
  `details.component` `hook/produce-message` and `details.reason` `message-not-produced`.
- **The `http` hook has `format: pact-message`**: today's request for a message (the hook context's
  new `interaction.pact-message.request`), and the reply read as the message. Its `transports` member
  routes a message as today's `--transports` does. A reply that is not a 2xx fails the hook.
- **`janus verify` asks for messages as today's verifier does** when its configuration names no
  `produce-message` hook, and takes `--transports NAME:PORT[/PATH]`; an `http` entry is where HTTP
  interactions go.
- **A transport names its own parts.** Its contribution declares `exchange-parts` (`initiating`,
  `answering`), and the engine spells no part name of its own. A served request that does not match
  is completed with `transport/dispose`, disposition `reject`, whose new `details` carry the
  mismatches; the HTTP transport still answers it with a 500 naming them. `TransportComponent` has a
  new required method, `exchange_parts`.
- **`verification/explain` shows a message's plan**, rooted at the `message` part, with the new legacy
  action `legacy:message-type`.

#### An interaction that needs a pact plugin is refused by name

- **Breaking: a v1–v4 interaction that needs a pact-plugins plugin fails** as `component-unavailable`
  before anything runs for it: no state is set up and nothing is sent. `details.component` is
  `pact-plugin/<name>`, `details.plugins` lists every plugin it needs, and `details.reason` is
  `pact-plugin` (ADR 0045). Until this release, a CSV or other plugin-backed HTTP interaction was
  verified with its body compared as text, which could pass while checking only part of the pact.
  A gRPC, protobuf or Avro message interaction was skipped and is now reported.
- **An interaction needs a plugin** when its `pluginConfiguration` names one, or when it uses a
  matcher only a plugin provides, which needs every plugin the pact's metadata names.
- **The rest of the pact is verified**, and the summary counts each refusal as a failure.
- **`upgrade/pact` drops such an interaction** with an `interaction-dropped` finding naming the
  plugin, and **`verification/explain` refuses it** with the same error.

#### A component's registry credential is declared in its source, and a run reads no environment for it

A component fetched from an OCI registry used to be fetched with `JANUS_OCI_USERNAME` and
`JANUS_OCI_PASSWORD` from the environment of whatever hosted the engine. So two runs of one configuration
could differ in whether they started, and nothing in the configuration said why (ADR 0052).

- **A component declaration's `source` takes `auth`**, in the broker descriptor's shape: `basic` with
  `username` and `password`, or `bearer` with a registry `token`. A host's loader interpolates `${VAR}` in
  it as in any member, and `hooks-host`'s loader does. A `basic` credential answers a `Basic` challenge and
  is presented to a `Bearer` challenge's token service; a `bearer` one is presented as it stands.
- **Breaking: a run presents that credential and no other.** `verification/verify`, `verification/explain`
  and `consumer-session/create` no longer read the two variables. A registry that wants a credential
  nobody declared refuses with `unauthorized`, inside `component-unavailable`, and the message says the
  credential belongs in the component source's `auth`. A configuration that relied on the variables adds
  `auth: { kind: basic, username: "${JANUS_OCI_USERNAME}", password: "${JANUS_OCI_PASSWORD}" }`.
- **Refused before anything is fetched:** an `auth` whose kind the loader cannot present, and an `auth`
  on a source that is not a registry. A malformed `auth` (not an object, a member that is not a string,
  `basic` without a password, `bearer` without a token) is an invalid declaration, and the message never
  quotes it.
- **The credential is never repeated**: the frame log shows an `auth` member's `kind` alone, as for a
  broker, and no error, event or summary carries it.
- **`janus component push` and `pull` still read the two variables**, having no configuration. When given
  them, the declaration they print carries the `auth` above.

`pact_janus_component_host`'s API follows: `Oci::new` takes no credentials, `Oci::pull`/`push` and
`WasmLoader::pull`/`push` take an `Option<&Credentials>`, and `Credentials` is an enum (`Basic`,
`Bearer`) with `from_declared`.

### Features

#### `values`, `eachKey`, `eachValue` and `arrayContains` rules verify as today

A v1–v4 pact whose body used one of these four matching rules used to fail every interaction that had
one: the legacy compiler compiled each to an error. They now compile as today's verifier applies them
(ADR 0042):

- `values` and `eachValue` on an object compare every entry of the reply with the pact's value for that
  key, or the pact's first value for a key it does not give. Keys are not compared. `eachValue` uses only
  its own rules, and on an array holds every element to them.
- `eachKey` holds every key of the reply to its rules, and compares the pact's own members where the reply
  has them.
- `arrayContains` requires each variant to match some element of the reply's array, in any order; one
  element may satisfy two variants. A variant with no rules is its element compared by equality. A
  variant that nothing matched fails with today's message,
  `Variant at index 0 (…) was not found in the actual list`.

Plan grammar v1's `legacy:array-contains`, which no compiler emitted before, now runs a template against
the array's elements instead of comparing one value: its children are the array, the template, and
optionally the variant's index and element. These rules on a path, header, query, form value or XML
element are still refused. `janus upgrade` still converts them approximately.

#### `verification/explain` compiles what a run compiles, and runs captured values

`verification/explain` now prints the plan a run executes, and can run it (ADR 0050).

- **`components`**: the project's declared components, resolved as `verification/verify`'s
  `target.components` are. A component's plan fragment is now in the plan `explain` prints. A contract's
  `content-types` reach the compiler, which they did not before.
- **An interaction a run would refuse is refused**: one whose requirement, declared content type or
  contributed fragment no loaded component satisfies now fails with `component-unavailable`, as
  `verify` fails it, where `explain` printed a generic plan.
- **`values`**, with optional `encoded`: captured values by path, as a golden corpus case gives them. The
  result then carries `executed`, with `status` (`matched` or `mismatched`), `mismatches` and the executed
  `text`. They are run with the run's content detection and the actions its components contribute.
- The subject's `variant` is now in the schema. The engine already read it.

`janus explain` gains `--config <file>`, which loads a verifier configuration's components, and
`--executed` now runs its values in the engine.

#### Contracts carry generators, filled where a value is produced

A shape node's `generator` member is now `{ "name": "<component>:<generator>", "config": { … } }`, and the
engine fills fresh values from it where a value is produced (ADR 0048). The example stays what a contract
records, so recording the same interaction twice still writes the same contract.

- **`verification/verify` fills a contract's request.** After `state-setup` and before `before-request`,
  every position the request's shapes give a generator gets a fresh value, on the provider's side, from
  the same provider-state values a pact's generators read. A slot carried as octets is decoded by its
  declared type, or the type it is labelled with, and encoded back by the same one. A generator that
  produces nothing keeps the recorded value, with a `generator-failed` warning, as for a pact.
- **A mock fills its reply on every exchange**, on the consumer's side, with the variant's resolved
  state parameters as provider-state values.
- **`generator/generate`'s context has `side`**, `provider` or `consumer`. The built-in `pact`
  component keeps the example for a generator that does not run on that side: `pact:ProviderState` on
  the consumer's.
- **`upgrade/pact` writes a v1–v4 generator onto the shape at its target**, as `pact:<type>` with the
  pact's members as its `config`, where until now it dropped every one. A generator no component
  provides (`MockServerURL`), one in a text, binary or multipart body, or one whose path names no
  position is still `generator-dropped`.
- **`upgrade/pact` declares a JSON body's type** in `content-types`, with no `requires` entry, so a
  reply with no `Content-Type` is decoded as JSON, as the pact's verification decodes it. A converted
  body's evidence is the pact's octets, as text when they are UTF-8.
- **`eachKey` and `eachValue` convert as the legacy compiler compiles them.** `eachKey`'s keys follow
  the rule's own matchers and its values are left open, reported as `rule-unmapped`. `eachValue` on a
  list becomes `each-like` with `min: 0`.
- **A new finding, `pending-dropped`**, for a v4 interaction marked pending, which a contract has no form
  for.
- **The built-in form component writes a number or a boolean as its text**, as the XML component does.

#### Hooks hardened: state calls retried, hook endpoints reached as a provider is, secrets kept out of logs

- **An `http` hook sends through the engine's HTTP client**, the one a provider and a broker are reached
  through, and takes a `client` member: the HTTP client options (TLS, proxies, timeouts, HTTP version). A
  state endpoint behind the provider's mutual TLS or private CA is reached with the same options as the
  provider (ADR 0044).
- **A state call is tried three times.** At `state-setup` and `state-teardown`, an answer of 5xx, 408 or 429
  is tried again after 100 ms and then 1 s. `client.retries` changes the count, and at any other point a
  request is tried once. `timeout-ms` now bounds each attempt. A state endpoint that fails once while it
  warms up passes, as it does under today's verifier.
- **`format: pact-state-change-query`** sends a state as query parameters with no body, as today's
  `--state-change-as-query` does.
- **An `exec` hook's deadline ends everything the command started**: its process group on Unix, its process
  tree on Windows. A command that exits while a child it started holds its output open is ended at the
  deadline too.
- **A scripted hook's memory and stack are bounded**, at 64 MiB and 256 KiB. A script that allocates or
  recurses without end fails as `errored` rather than taking the engine's process with it.
- **No hook secret is logged.** The `trace` log of each frame no longer repeats a hook's `config`, its
  `run.headers` or `run.env`, or the user information in an `http` hook's URL, and a failing `http` hook's
  message no longer repeats that user information.

#### `janus verify` takes today's verifier options, and the protocol gains filters, pacts by URL and a stop

`janus verify` now takes `pact_verifier_cli`'s long spellings and environment variables wherever they
mean what they did, and the Ruby verifier's as aliases (ADR 0053; `Documentation/verifier-migration.md`
has a row for every option).

Protocol, all additive:

- **`options.filter`** on `verification/verify`: `description` and `state` (regular expressions, searched
  for), `no-state`, `consumers`. An interaction it leaves out is skipped; a run it narrows is `filtered`
  and its narrowed pacts are not published (ADR 0041). One that matches no interaction is refused with a
  new error code, `filter-matches-nothing` (category `session`), carrying the `filter` and how many
  `interactions` there were. A filter that cannot be read is `malformed-frame`.
- **A `urls` source**: `{ kind: "urls", urls, auth?, client? }`. Each pact is fetched by its URL in the
  run, is never pending, and is published to its own links when a Pact Broker served it; otherwise its
  publication is `skipped` with `reason: "not-from-a-broker"`. `options.publish` is allowed with it.
- **`options.stop-on-first-failure`**: the run ends at the first failure that fails it (a pending one does
  not), and the summary says `stopped: "first-failure"`.
- `verification.schema.json` now also lists `options.variants` and `options.variant`.

For an embedding with its own broker client: `BrokerClient` gains `fetch_pact`, and `FetchedPact` a
`publishable` member.

CLI:

- Where the provider is: `--hostname`, `--port`/`-p` and `--transport https` when there is no
  `--provider-url`, which is no longer required on its own.
- Sources: `--file`/`-f`, `--dir`/`-d`, `--url`, `--webhook-callback-url`, `-b` for `--broker-url`,
  `-n` for `--provider-name`, and `PACT_BROKER_BASE_URL`, `PACT_PROVIDER_NAME`,
  `PACT_WEBHOOK_CALLBACK_URL`. One kind of source per run; a broker URL only the environment gave yields
  to files or URLs on the command line. `--publish` works with `--url` too.
- `-s`/`--state-change-url`, `--state-change-as-query`, `--state-change-teardown` write the state hooks.
- `--filter-description`, `--filter-state`, `--filter-no-state`, `--filter-consumer`/`-c`.
- `--exit-on-first-error`, `--consumer-version-tags`, `--retries`, `--ignore-no-pacts-error`, `-t` for
  `--token`, and, on every command, `--no-colour` and `--loglevel`, whose levels gain `off` (alias `none`).

#### `upgrade/pact` converts text, binary, form, XML and multipart bodies

Until now, `upgrade/pact` converted only JSON bodies. Any other body was carried across as the pact's octets
with a `body-not-parsed` finding, and nothing was asserted about it, so the contract verified less than its
pact (ADR 0047).

- **A body a built-in component reads declares its type.** A text body that is UTF-8, a form, XML and
  multipart get a `content-types` entry for their slot and a `requires` entry for `content/text`,
  `content/form`, `content/xml` or `content/multipart`. A multipart type is declared without its
  `boundary`. Each body's shape is over that component's document, built as the legacy compiler compares
  the body.
- **Octets stay undeclared**: a binary body, or text that is not UTF-8, is shaped as bytes with a base64
  `example` and `encoded: base64`.
- **A converted body's evidence is the pact's octets**: `encoded: text` when they are UTF-8, `base64`
  otherwise, with the pact's type in `content-type`. A replay sends them as they stand.
- **A pact that names no `Content-Type` header** gets a `content-type` member in that part's `headers`
  shape: `optional`, of a `regex` that admits what the pact's check of the reply's type admits. This
  applies to JSON bodies too, so a converted JSON interaction with no `Content-Type` header now has a
  `headers` shape, and a variant space of two.
- **A number or boolean rule on text** (a path, header, query or form value, an XML attribute or text)
  converts to the `regex` v1–v4 read the text by, where it converted to `integer`, `number` or
  `boolean`, which no string satisfies.
- **`eachValue` and `arrayContains`** convert with their own rules.
- **New finding codes**: `response-body-opened` (lossy), `body-type-on-header` (judgement) and
  `rule-as-pattern` (note). `body-not-parsed` is now raised only for a body that is not what its type says.
  `request-body-opened` and `rule-narrowed` are raised for the new body kinds too.

Two behaviours change outside `upgrade/pact`:

- **The built-in multipart component** decodes a slot whose declared type names no `boundary` at the
  boundary the slot's own label names.
- **The shape compiler quotes a member name a path cannot hold**, such as `a.b`, `''` or
  `@{urn:x}id`. Such a member used to be resolved as a different member, nested or missing, so a shape
  naming one matched the wrong value.

#### `upgrade/pact` can leave pending interactions out of the contract

A Janus contract has no pending interactions: whether a provider has yet to satisfy one is the broker's
to decide, from the provider's results, as it decides a pending pact (ADR 0051). `janus verify` keeps
honouring a v4 pact's `pending` flag, as today's verifier does.

- **`upgrade/pact` reads `options.exclude-pending`.** With `true`, each pending interaction in the pact
  is left out of the contract and reported as a new finding, `pending-excluded` (`lossy`), pointing at
  the interaction and naming it. Without it, nothing changes: each is converted without its flag, and
  reported as `pending-dropped`, whose message now says how to leave it out instead. An interaction
  left out is not counted again in `interaction-dropped`.
- **`janus upgrade --exclude-pending`** sends it, for a pact whose pending interactions are known to
  fail, whose upgraded contract would otherwise fail where the pact passes.
- **Every finding points at the interaction's position in the pact.** Upgrading used to count only the
  HTTP interactions, so a finding for one after a message or plugin interaction pointed at the wrong
  one, and the suffix `duplicate-description` gave a renamed interaction in such a pact was off by as
  many.

The protocol's `upgrade.schema.json` now lists every finding code the contract-file spec does, and the
generated bindings carry the new option.

### Fixes

#### `content-type` shapes match in live runs

A `content-type` shape, or a v1–v4 `contentType` matcher, failed every live verification and mock exchange
with "no content component is loaded": only the golden corpus runner gave the interpreter a detector. Both
paths now ask the session's content registry (ADR 0049).

- On a contract, a slot's type is the one the interaction declares for it, else the `Content-Type` it
  arrived with, and only a slot with neither is detected from its octets. A reply that labels JSON
  `text/plain` fails a `content-type` of `application/json`.
- A v1–v4 `contentType` matcher detects the type from the reply's octets, whatever they are labelled, as
  today's verifier does.
- Types are compared by essence: case and parameters aside, and `text/*` matches any text type.
- The built-in components detect JSON only. A `contentType` for a binary type such as `image/png` is not
  detected yet.

## 0.3.0 (2026-10-22)

### Breaking Changes

#### Providers and brokers are reached through one HTTP client, with TLS, proxy, timeout and HTTP/2 options

Every request to a provider or a Pact Broker now goes through one client, configured by one
document, the HTTP client options (component-interfaces spec §5.6, ADR 0035). It is today's
verifier's client (reqwest on rustls, the platform's trust store, proxies from the environment),
async and thread-free.

- **Breaking: a provider request times out after 5 s by default**, as today's verifier's does. It
  was 30 s, set by the kernel on every `transport/send`. Verification's sends now carry no
  `timeout-ms`; the HTTP transport's `client.timeouts.request-ms` bounds each request, and
  `janus verify --request-timeout` sets it.
- **Breaking: a variant that fails because the transport could not send** now carries the
  protocol's `component-failed` error (spec §10.2): `message` says why, and the component and its
  own error are under `details`. They were top-level `component` and `error` members, with no
  message.
- **The HTTP transport's drive options** are now specified: `base-url` (its path prefixes every
  request), `headers` (added to every request, replacing the interaction's own of that name in any
  case) and `client`. Options the transport cannot act on fail `verification/verify` with
  `component-failed` carrying `invalid-config` and the member's pointer.
- **The HTTP client options:** `tls.ca-certificates`, `tls.client-certificate` and `tls.insecure`;
  `proxy` (`environment`, the default, `none`, or `url` with `no-proxy`); `timeouts.request-ms` and
  `timeouts.connect-ms`; `http-version` (`1.1`, the default, `2` or `negotiate`); and `retries`, for
  a client that retries. Certificates and keys are PEM text, never paths.
- **The broker descriptor's `client` is read**, with the same document. With none, a broker is
  reached through the platform's trust store and the environment's proxies. It used to be reached
  through the HTTP library's bundled roots. `retries` replaces the fixed three attempts.
- **`janus verify` options:** today's `--base-path`, `--header`/`-H`, `--request-timeout` and
  `--disable-ssl-verification`, with today's environment variables; and new `--ca-cert`,
  `--client-cert`, `--client-key`, `--proxy`, `--no-proxy`, `--connect-timeout` and
  `--http-version`. `Documentation/verifier-migration.md` maps each of today's options.
- **What a provider sees:** no `Accept-Encoding: gzip` (as today's verifier), a `User-Agent` of
  `pact-janus/<version>` unless the interaction records one, and connections kept open between
  requests.
- **Never logged:** a client certificate's key, a `headers` value, and anything the HTTP stack
  writes at `trace`.

### Features

#### Form bodies verify, through a built-in form component

A v1–v4 pact whose body is `application/x-www-form-urlencoded` now verifies as today's verifier
compares it (ADR 0038). It used to fail before anything was sent, as `component-unavailable`.

- **A built-in `form` content component** decodes a form body into the query slot's model: an object
  whose members are arrays of strings, each name once, in the order it first appears. It encodes one
  back, writing a member that is one string as one value. Every embedding registers it after text,
  and `engine/hello` lists `content/form`. A Janus contract can declare a form body and shape it as it
  shapes a query.
- **A v1–v4 form body is compared as a query string**, as today's verifier compares one: each name's
  values in order, by the rule on the name or by equality, and a name the pact lacks is a mismatch in
  a response as well as a request. `explain` shows a form body's plan as it shows a query's.
- **A form body's request generators are applied**, each to one occurrence of its name, as
  `pact_models`' handler and pact-jvm apply them. Today's Rust verifier sends them unapplied, because
  it is built without that handler, so here Janus differs from it on purpose.
- `janus upgrade` still carries a form body across with a `body-not-parsed` finding.

#### An object's members keep the order they were written in

The engine used to sort every object's members, so a mock served a CSV body's columns, or a JSON
body's members, in alphabetical order whatever order the consumer declared them in. It now keeps
the order they arrived in (ADR 0037). Order is never compared: two objects with the same members are
equal in any order, so no verdict changes.

- **A mock serves members as the shape declares them**, and so does every document generated from a
  shape: the values a contract records, which a verifier sends as a request. A content component's
  `content/encode` is handed the author's order. A decoded body keeps the order the provider sent.
- **Plans, variant spaces and subsumption go by name, as before.** A plan does not change when a
  shape or a pact is written in another order. Dimension ids, the variants selected and every
  subsumption finding are unchanged.
- **`explain --executed` and mismatch messages show a captured value in the order it arrived**, not
  sorted.
- **A contract's bytes change only where its author's order was not alphabetical.** The canonical
  writer sorts the records and a shape node's own members by name as before. It keeps an `object`
  shape's `members`, examples, `any-of` options, recorded slot content and state parameter values
  as written (contract-file spec §2.4). A contract re-recorded with this engine is a new version at a
  broker only if one of those was out of name order. Provider shapes follow the same rule.
- **Engine output built from its own records** (`--output json`, a run summary, the `variants`
  result) is no longer sorted at every depth. It is just as deterministic.
- The v1–v4 compiler compiles a body as a document rather than as JSON, which is what lets form and
  XML bodies reach it later. It changes no plan.

#### Multipart bodies verify, through a built-in multipart component

A v1–v4 pact whose body is multipart now verifies as today's verifier compares it (ADR 0040). It used to
fail before anything was sent, as `component-unavailable`. No body kind is refused any more.

- **A built-in `multipart` content component** claims every `multipart/*` type. Every embedding registers
  it after form, and `engine/hello` lists `content/multipart`. It splits a body at the boundary its
  content type names, into a document keyed by part name: one member per name, each an array of the
  parts with that name, and unnamed parts under `""`. A part is an object of `headers`, `filename` and
  `body`. Each part's body is decoded by its own type through the built-in JSON, XML, text and form
  components; any other type is bytes. It encodes such a document back, choosing a boundary when the type
  names none, so a Janus contract can declare and serve a multipart body.
- **A v1–v4 multipart body is compared part by part**, as today's verifier compares one. Each of the
  pact's parts is found by name, or by position when it has none, and a missing part or a field where the
  pact has a file fails with today's messages. Then come the part's headers, and its body: a text field as
  text with the rules at `$.<part>`, and a file by its own type, with the rules under `$.<part>`. Parts the
  pact does not have are allowed.
- **Deliberate differences**, each where today's own behaviour is accidental: a field with a type of its own
  is compared as that type, not as text; a part with no `Content-Type` is text; unnamed parts are matched
  among the unnamed ones; and a part that is itself multipart is compared as octets.
- Plan grammar v1 gains `legacy:mime-part`.
- A multipart body's request generators are still not applied, as today. `janus upgrade` still carries a
  multipart body across with a `body-not-parsed` finding.

#### Text and binary bodies verify, through a built-in text component and bytes

A v1–v4 pact whose body is plain text or binary now verifies as today's verifier compares it
(ADR 0036). Both used to fail before anything was sent: text as `component-unavailable`, and a binary
body as `contract-invalid`.

- **A built-in `text` content component** decodes any `text/*` body as UTF-8 into a string, and
  encodes a string back. Every embedding registers it after JSON, `engine/hello` lists `content/text`,
  and a component a project declares for a `text/` type still comes first. It serves only a body whose
  shape admits a string: a `text/csv` body of rows with no CSV component declared is still refused as
  `component-unavailable` when the interaction arrives, now with `reason: compile-failed`.
- **A body no content component claims is now its octets**, the document model's bytes, wherever
  the engine decodes one. It used to be matched as absent. A Janus contract whose shape expected no
  body where the provider sends one of an unclaimed type now fails, as it should. A body that a
  component claims and cannot decode is still absent.
- **A v1–v4 body is read by the pact's content type**, as today's verifier picks a matcher: JSON as
  before, a binary type (`image/*`, `application/octet-stream`, and any type that is not text) as
  bytes, and other text as a string. Each is compared by the rules on `$`, or by equality. XML, form
  and multipart bodies are still `component-unavailable`.
- **A reply whose content type disagrees with the pact's fails**, with today's message (`Expected a
  body of 'text/plain' but the actual content type was 'text/html'`), when the pact names no
  `Content-Type` header. Plans show this as a new legacy action, `legacy:body-type`, so `explain`
  prints it for a JSON pact with no `Content-Type` header too. The reply's body is decoded as the
  pact's type whatever it is labelled.
- **A bytes mismatch names the first byte that differs.**
- **A corpus case may carry bytes**: `encoded` maps a path in `values` to `base64` (plan-grammar
  spec §6.1).

#### Verifying a v1–v4 pact applies its request generators, and a state-change reply's values reach them

A pact's request generators are now applied before the request is sent, as today's verifiers apply
them: the path, each header and query parameter, and every JSON body value a generator names. Before,
the recorded example was sent as it stood, so a pact whose path came from a `ProviderState`
generator asked the provider for the consumer test's id rather than the one the state handler had
just created (ADR 0034).

- **Values come from the built-in `pact` generator component**, through `generator/generate`, with
  `pact_models` producing them as today's Rust verifier does: `RandomInt`, `RandomDecimal`,
  `RandomHexadecimal`, `RandomString`, `Regex`, `Uuid`, `Date`, `Time`, `DateTime`, `RandomBoolean`
  and `ProviderState`. `MockServerURL` is the consumer side's and is left alone. Response generators
  are not applied, as today.
- **Provider-state values.** A `state-setup` hook result may carry `values`. A `pact-state-change`
  `http` hook reads a JSON object reply with no `outcome` member as those values, so a state endpoint
  that returns `{"id": 1234}` today feeds `${id}` unchanged. A `ProviderState` generator reads every
  state's `params`, then those values, a later one replacing an earlier one.
- **Changed for `pact-state-change` hooks:** a 2xx reply that is not JSON, or JSON that is not an
  object, is now `ok`, as today's verifiers read it. It was a `hook-result-invalid` failure.
- **A generator that produces nothing** (a `ProviderState` expression no state provided, say) leaves
  the recorded value, as today, and the run emits a `verification/warning` with code
  `generator-failed` naming the target, the generator and why. The verdict is unchanged.
- **New in the specifications:** the `values` member of a hook result and of the hook report
  (`report-data` only), the `example` and `provider-state` members of a generator's context, the
  component error codes `unknown-generator` and `generate-failed`, and the `verification/warning`
  event's row in the protocol's event table. All additive within v1.

A contract upgraded from such a pact still drops its generators (`generator-dropped`); that is
staged plan S1.19.

#### XML bodies verify, through a built-in XML component

A v1–v4 pact whose body is XML now verifies as today's verifier compares it (ADR 0039). It used to
fail before anything was sent, as `component-unavailable`.

- **A built-in `xml` content component** claims `application/xml`, `text/xml` and every `+xml` type.
  Every embedding registers it after JSON and before text, and `engine/hello` lists `content/xml`. It
  decodes an XML body into a document keyed by element name. The body is an object holding the root
  element under its local name. An element is an object of `#namespace` (when it has one), `@<name>`
  per attribute, `#text`, and an array of children per local name. It encodes such a document back, so
  a Janus contract can declare and serve an XML body.
- **A v1–v4 XML body is compared element by element**, as today's verifier compares one. Rules are found
  by pact's own XML paths (`$.a.b['@c']`, `['#text']`). Repeated children under a type rule are compared
  against the pact's first, a request has no attribute or child the pact lacks, and text is compared
  even when the pact has none. Every pact-specification case now runs, none skipped.
- **One deliberate difference:** an element the pact puts in no namespace matches its local name in any
  namespace, as the pact specification says. Today's verifier and pact-jvm compare the qualified name.
- **A type rule on text reads the text**, as today's verifier does. `integer`, `number`, `decimal` and
  `boolean` on a path, header, query or form value, or on XML attribute and text, accept text that parses
  as one. They used to fail it, because they compared the value's kind.
- **An XML body's request generators are applied**, to attributes and text, as today's verifier applies
  them.
- Plan grammar v1 gains `legacy:xml-children`, `legacy:xml-only-children` and `legacy:parses-as`. A
  path segment can be quoted, `['@{urn:names}name']`, for a member name a plain segment cannot hold.
- `janus upgrade` still carries an XML body across with a `body-not-parsed` finding.

### Fixes

#### Generated bindings list members in the order the schema writes them

`janus-sdk-gates bindings generate` now emits each type's members in the order its schema declares them,
however it was built. Before, the order depended on what was compiled alongside the generator. Built on its
own it sorted them alphabetically. Built in the release, next to the CLI, it inherited the kernel's
member-order setting (ADR 0037) and kept the schema's order. The bindings a release's gates generated
therefore differed from the ones checked in, so the release's bindings gate failed.

An SDK that checks its bindings against a release's gates regenerates them once. The change is member
order only: the JVM classes' `@JsonPropertyOrder` follows the schema, so they serialise members in that
order. No type, member or constant changes.

#### A bytes value in a plan shows its base64

`explain`, the executed form and mismatch messages printed a bytes value as `<8 byte(s)>`, which said
nothing about what the bytes were. They now print `BYTES(8, iVBORw0KGgo=)`: the length, then the
base64, as the forked engine did. The base64 is cut after 48 characters (the first 36 bytes) and ends
in `...` when it is longer (plan-grammar spec §3.1). A corpus that pinned the old form must accept the
new one.

#### A contract's executed plan shows the response it was scored on, not a failing request

When verifying a Janus contract, the `verification/executed-plan` event (and so
`janus verify --explain-failures`) rendered the whole interaction's plan. Its request half was
evaluated against nothing, because only the provider's reply is there to resolve against, so every
request check showed as an error, such as `ERROR(Expected <absent> to equal 'GET')`. The verdict was
never affected: only the response is scored.

The event's `text` is now the scored `response` subtree, the same as for a v1–v4 pact, so the plan
you read is the one that decided the verdict. Its `plan` member is unchanged.

#### Every HTTP request to a provider or a broker is logged in full at `debug`

At `--log-level debug` (or `RUST_LOG=debug janus-engine`), the HTTP library logs each request's
URL as `http://host:port/******`. It hides every path below `trace`, because it cannot know which
ones carry a secret. Now the HTTP transport and the broker client log each request themselves:
the method and the whole URL when it is sent, then the status when it is answered, or the error
when nothing answered. That makes debugging which requests ran possible without `trace`.

- **What is shown.** Provider paths come from the contract, and broker URLs are the broker's own
  links, so neither is hidden. User information in a URL (`http://user:password@…`) is removed,
  as everywhere else the engine logs a URL, and headers are not logged.
- **What does not change.** The HTTP library's own lines are still capped at `debug`, so its
  `trace` dump of request bytes, `Authorization` header included, is never logged.

#### A request the provider could not answer is reported once, on one line

`janus verify` printed a variant's `component-failed` error with its details as a JSON line under
it, and the engine logged the same failure again at `warn`, in Rust's debug format. Now the line
ends with the component's own code in brackets (`… frame with invalid size [transport-failed]`),
which is what the JSON added, and `--output json` still carries the whole error. The engine logs a
variant's failure, a transport failure or mismatches, at `debug`, since the run's result event
already reports it.

## 0.2.0 (2026-10-20)

### Breaking Changes

#### The `janus` command line is rebuilt: `--json` becomes `--output json`, and `upgrade --out` becomes `--write`

Two flags are renamed, so a script that runs `janus` must change to move to this version:

- `--json` is now `--output json` on `verify`, `check`, `upgrade`, `component push` and
  `component pull`. `--output text` is the default. This frees `--json <file>` for parity with
  `pact_verifier_cli`, where it writes a report to a file.
- `janus upgrade --out <file>` is now `--write <file>`, so it cannot be confused with `--output`.

The exit codes are unchanged: `0` done, `1` the subject failed, `2` the command could not run.
Everything else is new or fixed:

- **Stricter command lines.** A usage error now names the problem and shows the usage of the
  subcommand it is about, and exits 2. Mistakes that used to be ignored are now refused: a value
  that is not `warn` or `block`, an `--as-of` that is not a calendar date, an `--index` that is not
  a number, extra arguments, and flags that cannot be used together (`explain --spec` with `--index`
  or `--variant`; `explain --plan` with `--executed`; `upgrade --output json` with `--write` or
  `--quiet`). `component push --help` and `component pull --help` now exist.
- **`janus verify` no longer gives up on a slow run.** It used to fail with "the run stopped
  producing events" whenever 10 seconds passed with no events, such as a slow provider or a slow
  state hook. It now waits until the run ends.
- **A closed pipe is no longer a crash.** `janus verify ... | head` used to panic when `head`
  stopped reading. The command now runs to its end and exits with its own answer.
- **Help and usage errors name the program `janus`** on every platform; on Windows they said
  `janus.exe`. The same goes for `janus-engine`.
- **`janus check --output json`** now prints the "no provider shape supplied for ..." warning on
  stderr, as the text form always did.
- **New:** `--log-level <error|warn|info|debug|trace>` on every command (`RUST_LOG` still works when
  it is absent), `janus --version`, and `janus completions <shell>` for bash, zsh, fish, PowerShell
  and elvish. Logs are coloured only on a terminal, and never when `NO_COLOR` is set.
- **`janus-engine --version` and `--help`** now answer instead of waiting on stdin. SDKs start it
  with no arguments, as before. A frame whose `Content-Length` claims more bytes than the host sends
  is now an end-of-file error, not an allocation of the claimed size.

### Features

#### The engine protocol specifies how to verify from, and publish to, a Pact Broker

ADR 0032 decides that the broker client is the engine's, so no host speaks the broker's API. The
engine-protocol spec now specifies it, and the generated bindings carry the new types
(`BrokerDescriptor`, `BrokerAuth`, `ConsumerVersionSelector`, `PublishResults`, `VerifyOptions`,
`PublishContracts`):

- `verification/verify` takes a source of kind `broker` (the broker, the provider, consumer version
  selectors, the provider's branch and tags, pending and work-in-progress pacts), fetched inside the
  run, and an option `publish` that sends each pact's result to that pact's own link. A pending
  pact's failures do not fail the run.
- `broker/publish-contracts` publishes a consumer's contracts, reporting on a stream.
- The `broker` capability says whether an engine has a client. New event kinds:
  `verification/fetched`, `verification/published`, `broker/published`, `broker/finished`. New error
  code: `pacts-not-found`.

No engine has a broker client yet (staged plan S1.3 builds it), so every engine answers a `broker`
source, a `publish` option and `broker/publish-contracts` with `component-unavailable` naming
`broker`. A `broker` source used to be answered with `operation-unsupported`.

#### `janus explain` and `janus verify --explain-failures` colour the plan on a terminal

The plan's structure is in bold, its paths and values are coloured, and every `BOOL(false)` and
`ERROR(...)` is red, so the branch that failed is easy to find. Colour only wraps the text: with it
removed, the output is the plan-grammar spec's text form exactly (spec §3.3, new).

- **Where colour appears.** On a terminal, unless `NO_COLOR` is set or `TERM` is `dumb`. Anywhere
  when `CLICOLOR_FORCE` is set, which is how a CI log that shows colour asks for it. `NO_COLOR`
  wins over both. A pipe or a file gets plain text, as before.
- **What does not change.** The engine still renders the plan, and nothing in the protocol is
  styled: the `verification/explain` result and the `verification/executed-plan` event carry the
  same text as before. `explain --plan` prints JSON, never coloured.
- **For Rust hosts.** The kernel reads a rendered plan back as tokens (`plan::tokens`), so a host
  can colour it without parsing the text form itself. Every text form the corpora record reads
  back with nothing lost.

#### A run's summary counts its variants per source document

The summary `verification/finished` carries gains `pairs` (ADR 0033). It is positionally parallel
to `consumers` and `providers`, with one entry per source document: its `consumer` and
`provider`, its `status` (`verified`, `failed`, or `incomplete` when the run stopped before
finishing it), and its own `variants` counts. The run-level `variants` is their sum. A pending
document that failed is `failed` in its entry; whether that fails the run is still the run's
`status`.

`subsumption/decide`, and so `janus check`, now reports a pair's own variant counts for a run over
several contracts. When a run verified two documents between the same consumer and provider, for
example a consumer's `main` and deployed pacts fetched from a broker, their counts are added up.
Before, the counts were left out for any run over more than one pair. A summary from before `pairs`
is read as it was.

#### `janus publish` and `broker/publish-contracts` publish a consumer's contracts to a Pact Broker

`broker/publish-contracts` is built (engine-protocol spec §8.7, ADR 0032). It publishes Janus
contracts or v1–v4 pacts, all for one consumer, for a consumer version with its branch, tags and
build URL. Each is published as the broker's `pact` specification, so any Pact Broker since 2.86.0
accepts it.

- **The documents are checked first.** Every document is read as `verification/verify` reads an
  inline one, so the operation refuses a document it could not verify
  (`contract-version-unsupported` or `contract-invalid`, with pointers under `/contracts`) and
  documents from two consumers (`malformed-frame`) before it contacts the broker.
- **What is published is the document as sent,** including members this engine does not know,
  written as compact JSON with its members in name order.
- **The outcome arrives on a stream**, in a broker session: one `broker/published` per contract,
  then `broker/finished`, which carries the broker's URL (without credentials), the consumer and its
  version, every contract's outcome, and the broker's notices as text. The broker accepts or refuses
  a publication whole. A refusal, or a broker that cannot be reached, is `failed`, with
  `component-failed` naming `broker` and carrying the client's own error.
- **Compression only where the broker reads it.** The client gzips a publication only when the
  broker sends `Accept-Encoding: gzip` (RFC 7694), and resends it uncompressed after a 415. Today's
  Pact Broker sends no such header and refuses a gzipped body, so publications go uncompressed.

`janus publish <contract-or-pact>...` drives it, with the options of today's `pact-broker publish`:
`--consumer-app-version` (`-a`), `--branch`, `--tag` (`-t`), `--build-url`,
`--broker-base-url` (`-b`), `--broker-username` (`-u`), `--broker-password` (`-p`) and
`--broker-token` (`-k`). The broker URL and credentials can also come from `PACT_BROKER_BASE_URL`,
`PACT_BROKER_USERNAME`, `PACT_BROKER_PASSWORD` and `PACT_BROKER_TOKEN`. Documents from several
consumers are published one consumer at a time. The exit status is 0 when everything was published,
and 2 otherwise. Not carried over: `--auto-detect-version-properties`, `--tag-with-git-branch` and
`--merge`.

#### A release carries the gates an SDK's CI runs, and the specification they run against

Two kinds of file join every release:

- `janus-sdk-gates-<triple>` (`.exe` on Windows) for the same five targets as `janus-engine`: one
  statically linked binary holding the conformance check (`janus-sdk-gates conformance check
  <report.json>`), the thinness audit (`janus-sdk-gates thinness check`, which reads the
  `thinness.json` at the SDK's root) and the binding generator (`janus-sdk-gates bindings generate
  --only <language> --sdk <dir>`).
- `janus-spec.tar.gz`: the conformance suite, the corpora, the behavioural specification, and the
  schemas the bindings are generated from, at the paths they have in the repository. Point the gates
  at it with `--spec <dir>`, and an SDK's conformance driver with `JANUS_SPEC`.

An SDK that pins this version can run its conformance, thinness and bindings gates from the release
alone, with no checkout of this repository and no Rust toolchain. Both are listed in `SHA256SUMS`
and attested like every other file.

#### `janus verify` and `janus-engine` verify from a Pact Broker, and publish results back

Both native binaries now have a Pact Broker client (ADR 0032), and `engine/hello` declares the
`broker` capability. The offline WASM artifact still has none, and still answers every
broker-facing request with `component-unavailable` naming `broker`.

- **`verification/verify` takes a source of kind `broker`.** The run fetches the pacts the
  consumer version selectors choose, with pending and work-in-progress status, and reports them as
  a `verification/fetched` event before verifying anything. A fetch that fails ends the run with
  `component-failed` naming `broker`, carrying the client's own error (`broker-unreachable`,
  `broker-refused`, `broker-response-invalid`). Selectors that select nothing end it with
  `pacts-not-found`, unless the source says `require-pacts: false`.
- **Pending pacts and pending interactions don't fail the run.** This covers a pending pact, a
  work-in-progress pact, and a v4 interaction marked `pending` from any source, including a file.
  Their results say `pending: true` and are still counted in `variants`. A broker run's summary
  says per source whether it was `pending`.
- **`options.publish` publishes each pact's result to that pact's own link** when the run ends,
  keyed by the broker's interaction ids, which now ride in each interaction reference as `id`. It
  records the provider version's branch and tags first. Each publication is a
  `verification/published` event, and the summary lists them as `publication`. A publish that
  fails is reported and does not change the verdict. `publish` with an `inline` source is refused
  as `malformed-frame`.
- **Every link is fetched from the broker you named**, as today's verifier does. Of a link the broker
  writes, only the path and query are kept, and the broker URL's context path is added when the link
  lacks it. So a broker behind a proxy that writes links with an internal host name still works.
- **The client retries only what waiting can fix.** A broker that does not answer, or answers
  with a 5xx, is tried three times in all, with a short backoff. A 429 is retried only when it carries
  `Retry-After`, after that delay. PactFlow answers 429 for a plan's limit, and no retry gets past
  that. A `Retry-After` longer than 10 seconds is reported at once, with the delay, rather than waited
  for. Everything else the broker refuses is reported at once as `broker-refused`.
- **`janus verify` has today's broker options**, spelled as `pact_verifier_cli` spells them:
  `--broker-url`, `--provider-name`, `--consumer-version-selectors`, `--enable-pending`,
  `--include-wip-pacts-since`, `--provider-version`, `--provider-branch`, `--provider-tags`,
  `--publish`, `--build-url`, and `--user`/`--password`/`--token`, which also answer to
  `--broker-user`/`--broker-password`/`--broker-token`. The credentials can also come
  from `PACT_BROKER_USERNAME`, `PACT_BROKER_PASSWORD` and `PACT_BROKER_TOKEN`. As with today's
  verifier, pending and work-in-progress pacts are asked for only when selectors are given.
- **Short flags, and help for a bare command.** Every command's `--log-level` is also `-l`, as
  today's verifier spells it, and `janus verify`'s `--provider-url` is also `-u` and its `--output`
  `-o`. Today's verifier reads `-u` as a pact URL (`--url`), so a moved script that passes one gets
  a usage error. Every command that takes arguments (`verify`, `check`, `explain`, `upgrade`,
  `publish`, `component push`, `component pull`, `completions`) prints its help when given none,
  and exits 2 as before.
- **No credential is logged, at any level.** At `trace`, `janus` and `janus-engine` log every frame
  with each broker descriptor's `auth` reduced to its `kind`, and each `url` without user
  information. The HTTP library's own logging stops at `debug`, where it redacts headers, because
  its `trace` output dumps raw request bytes, `Authorization` included. Below `debug` it follows
  the level asked for, like everything else.

What the ledger says: every broker fixture now agrees with today's verifier, including what each run
publishes, and so does the compatibility suite's pending v4 interaction. The disagreements left are
plain-text, XML, form, multipart and binary bodies (S1.6), a repeated response header (S3.3), and a
provider-state call that is not retried (S1.9).

### Fixes

#### A verification run that crashes still ends its event stream

If a bug stopped a verification run part way, its stream never sent a terminal event, so a host
polling `events/poll` until `last: true` waited forever. The run now ends with
`verification/finished`, carrying `status: failed` and an `error` member: an `EngineError` with code
`internal` and the panic's message. The tallies died with the run, so `variants` and `failures` may
be absent from that summary (engine-protocol spec §9.6).

A host can rely on this: poll until the terminal event, with no timeout of its own. An empty poll
means nothing happened within `wait-ms`, never that the run is gone.

#### A regex in a v1–v4 pact matches the whole value, as it does in today's verifiers

Janus matched a pact's regex anywhere in the value, so `\d{4}-\d{2}-\d{2}` accepted
`2026-07-30 or later`, and `PENDING|SHIPPED` accepted `NOT SHIPPED`. Today's verifiers match it
against the whole value (pact-reference and pact-jvm both do), and now Janus does too:

- **Verifying a v1–v4 pact**, the pattern is compiled anchored, `^(?:…)$`, and `explain` and the
  executed plan print it that way. A provider that passed only because a pattern matched part of a
  value now fails, as it does under today's verifier.
- **`janus upgrade`** writes the anchored pattern into the contract, so a converted pact keeps its
  verdicts. A contract upgraded by an earlier release still has the unanchored pattern, which a
  shape matches anywhere; upgrade it again to get the pact's behaviour.

A regex in a shape (`"shape": "regex"`) is unchanged: it matches anywhere, and an author anchors
it with `^` and `$` (shape-language spec §4.2).

#### The verifier fixture corpus gains broker fixtures

`corpora/verifier/` in `janus-spec.tar.gz` now holds fixtures verified from a Pact Broker. Their
pacts are published to a real broker first, and both verifiers fetch them from it and publish their
results back. They cover the sample provider's own pact, pending and not-pending pacts, a
work-in-progress pact, a pact the consumer version selectors do not fetch, and the
pact-compatibility-suite's four broker scenarios, which were skipped until now. A fixture's `broker`
member says how its pacts are published, what was verified before the run, and the options the
verifiers get. `disagreements.json` gains keys `<pact>/published` for what a run published, and a
verdict `absent`.

Running them takes the Pact Broker pinned in `tools/verifier-diff/pact-broker.json`, which is not
in the archive: anything reading the corpus from the archive alone should skip a fixture with a
`broker` member. Nothing an SDK runs today reads the corpus.

What the ledger says about this release: `janus verify` cannot fetch from a broker or publish
results yet (S1.3). Every broker fixture is a disagreement until it can.

#### `janus-spec.tar.gz` carries the verifier fixture corpus

The specification archive gains `corpora/verifier/`: pacts with the providers that answer them, and
`disagreements.json`, every verdict on which `janus verify` and today's `pact_verifier_cli` (1.3.5)
are known to disagree, each with the plan item that accounts for it. The fixtures include the
pact-compatibility-suite's HTTP provider scenarios, V1 to V4 (Apache-2.0). Nothing an SDK runs today
reads it. A provider integration (staged plan S1.15) will be held to it.

What the ledger says about this release, for anyone deciding whether `janus verify` can replace
today's verifier yet: plain-text, XML, form, multipart and binary bodies are not verified (S1.6); a
pending interaction fails the run (S1.3); a repeated response header is judged as one list (S3.3);
and a failed provider-state call is not retried, where today's verifier retries it eight times
(S1.9).

## 0.1.0 (2026-10-12)

### Features

#### The first release

`janus-engine` and the `janus` CLI as statically linked binaries for five targets, and the engine as a WASM component for offline operations (`janus-engine.wasm`), with a `SHA256SUMS` file and build provenance attestations.

The engine speaks protocol version 1 and reads plan grammars `v1` and `v0`.
