# 0139 — Incubate a Ruby SDK that spawns the engine, with bindings the pipeline renders as views over a Hash

- **Status**: accepted
- **Date**: 2026-12-22
- **Plan tasks**: S6.1b (S6.1, the second of stage 6's SDKs), S6.1b1
- **Evidence**: [ADR 0124](0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md),
  whose decisions 1 and 2 this follows; a spike of quicktype 26.0.0 over the normalised schema sets
  `bindings stage` writes (below); the `pact` gem 2.1.2

## Context

The Drift team asked for a Ruby SDK ([feedback](../feedback/drift-pact-8291.md), item 1). It is built as the
Rust one was: generated bindings, an idiomatic layer, both sides, the conformance suite and a facade. What
Ruby has not got is an obvious generator. The other three have one each (json-schema-to-typescript,
jsonschema2pojo, typify). The plan named two candidates: quicktype's Ruby output, or plain hashes checked
against the schemas at the boundary.

A spike ran quicktype over the five sets:

- `protocol` does not generate: "Internal error: We have additional properties but want to make a class", on
  `Capabilities`, which `Hello` and `HelloResult` contain.
- `shape` generates eight classes for five types. The recursive one a reader works with is called
  `ItemsValue`, not `Shape`, because quicktype merges similar classes and names what it merged itself.
- Every contract in `corpora/contracts/` changed when read and written back. A member the schema leaves
  to another (a recorded variant's `origin`) was dropped, and every absent optional member came back as
  `null`. Each `--strictness` setting
  does the same, and it breaks the open-world rule (engine-protocol spec §2.2).
- The code needs `dry-struct` and `dry-types`, and seven gems under them, in every user's bundle.

Ruby has no types for a generator to give. What bindings are worth here is that a member's name is written
once, from the schema: `result["varients"]` is `nil`, and the test that reads it fails somewhere else.

## Decision

1. **The Ruby SDK spawns `janus-engine`** and resolves it as the other three do, by `JANUS_ENGINE` or its
   pinned digest (ADR 0023, ADR 0029, ADR 0060). It incubates in `sdks/ruby/`, depends on nothing else in
   the repository, and graduates into pact-ruby (ADR 0027 decision 3).
2. **`tools/bindings` renders its bindings itself**, in `src/ruby.rs`, from the same normalised schemas the
   other generators read. `generate --only ruby` needs no Ruby, and works from a release through
   `janus-sdk-gates`. `sdks/bindings.json` gives each set a `ruby` file and module.
3. **A generated class is a view over the Hash `JSON.parse` returned**, which it holds and never copies.
   It has a reader per member (`content-type` is read by `content_type`), answering nested documents
   as their own classes, with the schema's description and a YARD type. So a document read and written
   back is unchanged, unnamed members and nulls included, and `document["origin"]` reads what no reader
   names. A type that is only a string, a list or a map of something is read as that and has no class.
4. **A document is built with keywords**, `RequestFrame.new(type:, id:, op:, body:)`. A member the type does
   not have, or a required one left out, is an `ArgumentError`; one given `nil` is left out. Nothing else is
   validated: the engine does that, and answers with its own errors.
5. **What a view does is hand-written once**, in `PactJanus::Document`, which each class extends. It is
   part of the SDK's hand-written code, which the thinness audit counts. Its `inspect` shows the members
   a document has and none of their values, since one may be a broker's token.
6. **The gem is `pact_janus`, its module `PactJanus`**, not `Pact::Janus`: `Pact` is the `pact` gem's
   namespace, which it loads with Zeitwerk, and a suite moving over has both in its bundle. It needs Ruby
   3.2, the oldest the Pact Broker supports, and depends on no gem. CI runs its specs on 3.2 and on 3.4.

## Alternatives considered

- **quicktype**: it cannot read `protocol`, and changes the documents it can read.
- **Plain hashes, checked against the schemas when they cross the boundary.** It needs a JSON Schema gem in
  every user's bundle and the schemas in ours, to repeat validation the engine does. It finds a mistyped
  member only where it is written, not where it is read.
- **`Data` or `Struct` classes.** Neither has a place for a member its class does not name, nor tells an
  absent member from a null one, so each would need a second store beside it.
- **RBS signatures over plain hashes**, the nearest thing to TypeScript's bindings. They help only a user
  who runs Steep. The pipeline could write them beside the classes if users ask.

## Consequences

- The pipeline owns a renderer, about 340 lines, where the others own a preparation. A schema that uses a
  form it has no reading for fails generation, naming the type.
- A reader may have the name of a method every object has: a hook's `run.method` is its HTTP method and
  no longer `Object#method`. A name the class itself needs (`hash`, `to_h`) fails generation instead.
- A view shares its Hash. Code that changes one changes the document, and the SDK never does.
- `sdks/ruby/spec/bindings_spec.rb` cannot test a round trip by comparing a view with its own Hash. It
  builds each document again from what its readers answer, for every worked example and corpus contract.
- **Tripwire**: a generator that keeps unnamed members and absence would be reconsidered, as would RBS if
  users ask for types.
