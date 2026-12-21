# 0136 — Read YAML bodies through a built-in `yaml` component, by the core schema

- **Status**: accepted
- **Date**: 2026-12-21
- **Plan tasks**: S6.13 (the build); S6.14 (a consumer's shape from a JSON Schema, over this document);
  S6.15 (a part's own declared type, which decision 5 needs)
- **Evidence**: the Drift team's feedback ([`feedback/drift-pact-8291.md`](../feedback/drift-pact-8291.md),
  item 2); YAML 1.2.2 §10.3, the core schema; RFC 9512, which registers `application/yaml` and `+yaml`;
  `pact_matching` 2.2.0's `BODY_MATCHERS`, which have none for YAML; S1.1's `bodies/yaml` and
  `bodies/yaml-part` fixtures; component-interfaces spec §2.4, §6.1, §6.4

## Context

A YAML body reaches a shape as bytes, or as one string under `text/yaml`. Drift's bundle message carries
its test cases as `application/vnd.smartbear.drift.testcase+yaml` parts, and its consumer can say what
file name a part has and what text is in it, and nothing about its members.

YAML's data model is close to the shape language's: mappings, sequences and scalars. Four things have to
be decided before a component can read it:

- **Where the component lives.** A project can declare one today. Protobuf is shipped that way (ADR
  0123), because it has to be granted the `.proto` files. YAML needs no grant.
- **What a scalar is.** YAML 1.1 reads `no` as false, `0777` as 511 and `12:30` as 750. YAML 1.2's core
  schema reads them as text, 777 and text.
- **What a document cannot hold**: a mapping key that is a list, a tag nobody knows, two documents in one
  stream, a number with no JSON form.
- **v1–v4 pacts.** Today's verifier has no YAML matcher. It compares `application/yaml` and `+yaml`
  bodies as octets and `text/yaml` as text, so the same document written another way fails. The engine
  decodes a pact's reply through the same components as a contract's, so a YAML component would give the
  plan a document to compare with the pact's text, and fail every YAML pact there is.

## Decision

1. **YAML is a built-in content component, `yaml`.** It claims `application/yaml`, the older names
   `application/x-yaml`, `text/yaml` and `text/x-yaml`, and `application/*+yaml` and `text/*+yaml`. Every
   embedding registers it, `janus-engine.wasm` included, before `text`, which claims all of `text/*`.
   It needs nothing granted, its parser is pure Rust and small, and a project with a YAML body should not
   have to fetch and pin a component to check it.
2. **A body is one YAML document, read by YAML 1.2's core schema.**
   - A mapping is an object, its members in order (ADR 0037); a sequence an array. A plain scalar is
     null, a boolean, a number or a string as the core schema's patterns say, and a quoted or block one is
     a string. The core schema's own tags (`!!str`, `!!int`, …) are honoured, and a value that is not what
     its tag says is refused.
   - A number's kind is how it is written (ADR 0072), read as a JSON body's is: `100` is an integer, `100.0`,
     `1e2` and `.5` are decimals, `0x10` and `0o17` integers.
   - A key is its scalar's text as written: `1`, `true` and `~` are the members `"1"`, `"true"` and `"~"`.
   - An alias is what its anchor names.
   - **Refused, as `decode-failed` with the line:** a stream of several documents, a key that is a list or
     a mapping, a key given twice, an alias inside the node it names, more than 128 levels of nesting, and
     aliases that expand to more than 64 MiB. Each has no reading a shape could rely on, or is an attack.
   - **Read, with a degradation at its path** (spec §6.4, ADR 0101), which a verification reports as a
     warning: a tag outside the core schema (`tag-dropped`), the value read as if it had none; `.inf`,
     `.nan` and a number no finite double holds (`number-as-text`); and `<<` (`merge-key-not-merged`), which
     YAML 1.2 dropped, read as a member of that name. Comments, styles and layout are never in the
     document, which the handshake says once (`comments-dropped`).
   - No octets are no document, as for JSON, so an empty body is an absent one. Octets that hold only
     comments are `null`.
   - It reads UTF-8. Other encodings are S6.5's. It detects nothing: almost any text is YAML.
3. **It writes block style, a scalar a line, in the document's order.** A string is written plain only when
   no reader takes it for anything else, YAML 1.1's included, so `NO`, `12:30` and `2026-12-21` are quoted:
   the consumer's own parser may be a 1.1 one. Octets inside a document are refused, since the core schema
   has no binary.
4. **A v1–v4 pact's reply is read as today's verifier compares it, whatever component claims its type.** The
   run gives a pact's replies a view of its content components in which a type today's verifier has no
   matcher for is text or octets (`engine/kernel/src/legacy/content.rs`). It covers a multipart body's parts,
   and declared components too: a project that declares a CSV component for its contracts no longer changes
   what a `text/csv` pact is compared with.
5. **`janus upgrade` declares a v1–v4 YAML body as text.** Its slot's type is `text/plain`, its shape the
   text under the pact's rules, its evidence the pact's octets under the pact's own type, and the reply's
   label is held to the pact's as every body's is (ADR 0047 decision 6). A compatibility facade records the
   same way, and its mock serves the text the test wrote, comments included. **A YAML part of a multipart
   body cannot be converted**: a part is read by its own label, which a contract has no way to override. Its
   body becomes `any`, reported as `body-not-parsed`, `lossy`. S6.15 gives a contract a way to say it.

## Alternatives considered

- **Ship it as a declared component, as protobuf is.** No contract would change meaning, and no name would
  be taken. But every project with a YAML body would fetch, pin and declare a file in each suite and each
  verifier configuration to read a format as common as XML, which is built in.
- **Read YAML 1.1**, since many parsers still do. `country: NO` would be `false` to a shape while the
  consumer's 1.2 parser reads `"NO"`. RFC 9512 recommends 1.2, and the written form is safe for both.
- **Read a stream of several documents as an array.** A stream of one document that is a list and a stream
  of two would then be one value. An array only when there are several would make a shape's reading depend
  on what arrived.
- **Refuse an unknown tag.** CloudFormation's `!Ref` would make a whole template unreadable to a shape
  about one other member. A warning at the tag says what was not compared.
- **Merge `<<`.** Common in CI files, and most 1.1 parsers do. But a 1.2 parser does not, and the engine
  cannot know which the consumer has.
- **Give a slot its text when its shape admits only a string.** Old contracts and converted parts would
  keep working. But what a body is would then depend on what is asked of it: `"hello"` in quotes would be
  one thing to `regex` and another to `string` inside a `oneOf`.
- **Convert a YAML part to a shape that expects text.** The contract would fail every provider. An
  upgrade that cannot pass is no use, and `any` says honestly what is asserted.
- **`serde_yaml_ng`, already in the tree for configuration.** It returns values, so a key's and a number's
  text as written are gone, and it is a wrapper over a C library translated to unsafe Rust.
  `saphyr-parser` gives events, passes the YAML test suite, and has two small dependencies.

## Consequences

- **A contract that describes a YAML body or part as text changes meaning.** `content("text/yaml",
  regex(...))`, or a `regex` on a `+yaml` part, was matched against the text and now meets a document. Such a
  contract fails until it is recorded again with the body's members. The type of a whole body can also be
  written as `text/plain`, which reads it as text. This is why the change is a `major` one before 1.0.
- **`yaml` is taken.** A declared component named `yaml` is now `component-conflict` (spec §2.4), and is
  renamed. Under any other name it is still asked before the built-in one. The component author guide's
  worked example was named `yaml`, and is now `toml`.
- `live/yaml-part` holds every SDK to a message with a YAML part. No SDK changed: `content` already names a
  type and a document.
- S1.1's `bodies/yaml` has YAML bodies under each type, and `bodies/yaml-part` in a part. Both paths agree
  with today's verifier wherever they did before the component existed. The two verdicts the upgraded
  part loses are in the upgrade's ledger, naming this decision.
- Those fixtures found two older gaps, which any type has: an unlabelled reply today's verifier detects as
  another type, and an empty body under a `type` rule on text or octets. `janus verify` passes both, and
  today's verifier fails them. They are S1.42.
- **Tripwire**: if pilots' YAML turns out to be mostly streams of several documents, or merged keys their
  parsers resolve, decision 2 is revisited with an option on the slot's type rather than a new default.
