# Janus issues found while building the Drift/PFA bundle contract test (PACT-8291)

> Copied on 2026-12-18 from the Drift repository (`Documentation/Spikes/janus-feedback-pact-8291.md`),
> where it is kept as a running list. The table below is the Drift team's, as written; the
> [answers](#answers) after it are this project's.

A running list for the pact-janus project: gaps, surprises and the workarounds we used. Add an entry whenever Janus makes
us work around something. SDK versions used so far: Rust SDK 0.1.1 (engine 0.8.4), TypeScript SDK 0.2.8.

Status is one of **open** (nothing done on our side to avoid it), **worked around** or **to confirm**.

| # | Issue | Impact and workaround | Status |
| --- | --- | --- | --- |
| 1 | **No Ruby SDK.** PactFlow is a Ruby application, and its real bundle code (`DriftResultParser`) is Ruby. | The consumer test is in TypeScript with a stand-in reader (`bundle_reader.ts`), so the real parsing code is not exercised. Port to Ruby when an SDK exists, or call the real reader from the test. | open |
| 2 | **No built-in YAML content component.** The engine has form, JSON, multipart, OAuth2, text and XML. | A `testcase-N` part (`application/vnd.smartbear.drift.testcase+yaml`) arrives as bytes. We can only pin its content type, filename and a marker regex (`drift-testcase-file:\s*v1`), and cannot check it against `drift.testcases.v1.schema.json`. A declared component (ADR 0103) might do it, which we have not tried. | worked around |
| 3 | **The Rust consumer facade has no way to put matching rules on a non-JSON body.** `MessageInteractionBuilder::body(bytes, content_type)` takes bytes only, and `json_body` is the only rules-aware body method. | Set `i.message_contents.rules` directly with `pact_models` types and `$.<part>.<field>` paths. It works (a `Timestamp` and a `Regex` rule reached the contract as `datetime` and `regex` shapes), but it needs a `pact_models` dependency and knowledge of the multipart path convention. | worked around |
| 4 | **The pact_verifier-shaped Rust facade (`pact_janus_verifier`) asks for a message over HTTP only**, by POSTing the description and states to a URL. The core SDK crate (`pact_janus`) does have in-process producers (`Verifier::message`, `ProducedMessage`), but that is not obvious from the facade docs. | Used the core SDK, so Drift needs no HTTP shim. Worth saying in the facade's docs and in `provider-test-migration.md`. (Corrected: this row first said that no in-process producer existed.) | worked around |
| 5 | **Message plus multipart is not documented, in either SDK.** The TypeScript multipart example is HTTP only, and the Rust tests have no multipart. | Found by experiment: in TypeScript, `content("multipart/form-data; boundary=...", { "<part>": [{ headers, filename, body }] })` works, and in Rust `body(bytes, content_type)` works. A worked example would have saved the experiment. | open |
| 6 | **`regex()` in the TypeScript SDK refuses regex flags** (`/i`) and asks for `(?i)` in the pattern. | The error message is clear, so this is minor. Write the flag inline. | worked around |
| 7 | **The engine's example bytes differ from real output in header order and case.** The generated message has lower-case headers with `content-disposition` before `content-type`, where Drift writes `Content-Type` first. | No effect on matching (headers are matched by name), but the example in the contract is not byte-for-byte what Drift writes. | open (minor) |
| 8 | **An unexplained `None` from the Rust facade.** In the first spike, `m.contents.contents.value_as_string()` of the multipart message returned `None`, though the body is UTF-8 text. | Not needed for the test, so not investigated. | to confirm |
| 9 | **Both SDKs are release files, not packages on npm or crates.io, and the engine is downloaded on first use.** The test run printed `fetching janus-engine 0.8.4 from https://github.com/...`. | The TypeScript SDK is installed from its release tarball URL and pinned by hash in the lockfile. CI needs network access to GitHub at test time, or `JANUS_ENGINE` / `JANUS_ENGINE_MIRROR`. Renovate may not track the tarball version. | to confirm in CI |
| 10 | **A Janus contract is `*.janus.json` with `$format: janus-contract/1`, and PactFlow stores it only because it is published with `specification: "pact"`.** | The broker ignores fields it does not know, so it stores the contract, but it may not render it. The broker-side Janus support is behind a feature flag (`Documentation/broker-pr-series.md` in pact-janus). | worked around |
| 11 | **A changed multipart boundary fails with a misleading message.** The arrival is decoded using the contract's declared type, boundary included, so a bundle with another boundary fails as `could not be decoded as 'multipart/form-data; boundary=DRIFT-BOUNDARY-MARKER': incomplete multipart stream`, whatever content type the producer gave. | The failure is what we want (PactFlow's parser hardcodes the boundary), but nothing says "the boundary differs". The producer's own content type is ignored for decoding, which is surprising. | open |
| 12 | **A missing part gives a long cascade of errors.** With `coverage-0` absent, the report has about 25 lines, one for every pinned member under it. | Readable but noisy. One error for the missing part, and the members left out, would be clearer. | open (minor) |
| 13 | **The contract file has to reach the provider by hand.** The consumer writes `*.janus.json` into its own repo, and the provider test takes a path (`DRIFT_BUNDLE_CONTRACT`). | Until the contract is published to a broker and the provider test fetches it (the `Source::Broker` form), CI cannot run the provider test without a copy of the file. | open |
| 14 | **The SDK is a git dependency in a workspace that has none.** `pact_janus` comes from a tag of the pact-janus repository, since it is not on crates.io (see 9). | It added 6 packages to `Cargo.lock` and needs GitHub at build time. It is a dev-dependency of `verifier-cli` only. | worked around |

## Answers

Reviewed against the repository at `8f67b5e` (2026-12-18). Each answer says whether the item is a gap
in Janus, works as designed, or is solved already, and what follows from it.

1. **No Ruby SDK** — *a gap, now planned as S6.1b.* S6.1 listed Ruby among the SDKs the community may
   build, but only the Rust SDK (S6.1a) had a numbered item. `engine/wasm/hosts/ruby` runs the engine
   inside a Ruby process, but it is the host a Pact Broker writes (ADR 0092), not an SDK. S6.1b in the
   [staged plan](../staged-implementation-plan.md) is a Ruby SDK built as the Rust one was, with a
   facade for pact-ruby, and its exit includes a Ruby consumer test of a multipart message.
2. **No YAML content component** — *a gap: the component is done, the schema is planned as S6.14.* YAML is a
   built-in content component (S6.13,
   [ADR 0136](../decisions/0136-read-yaml-bodies-through-a-built-in-yaml-component-by-the-core-schema.md)):
   a `+yaml` part's body is the document it holds, so a shape describes its members and a failure names the
   one that differs. The conformance case `live/yaml-part` is a bundle with one. **A contract that pins a
   marker in the part's text (`drift-testcase-file:\s*v1`) stops matching with that engine**, since the body
   is no longer text: describe the marker as a member instead, and record the contract again. A pact made
   through the Rust facade converts a YAML part with nothing asserted about its body (S6.15 gives it back),
   which is another reason to use the native SDK there (item 3).
   No shape operator reads a JSON Schema, so checking a part against `drift.testcases.v1.schema.json` needs
   the schema imported into shapes, as `janus derive` imports OpenAPI. That is S6.14, a consumer's shape from
   a JSON Schema, moving `janus derive`'s mapping into the engine so an SDK can reach it.
3. **No matching rules on a non-JSON body in the Rust facade** — *as designed; use the native SDK.*
   `pact_janus_consumer` is pact_consumer's API, and pact_consumer's `MessageInteractionBuilder` has
   the same limit. The native SDK, `pact_janus`, describes any body with
   `shapes::content(media_type, document)`, as TypeScript's `content(...)` does:
   `janus.message(d).contents(|m| m.body(content("multipart/form-data; boundary=…", template!({ … }))))`.
   It needs no `pact_models` dependency and no knowledge of the `$.<part>.<field>` paths.
4. **The facade asks for a message over HTTP** — *a documentation gap, closed.* The facade is
   faithful: pact_verifier has no in-process producer either. The facade's crate documentation now
   shows `pact_janus::Verifier::message` and `ProducedMessage`, with an example, and so does
   [provider-test-migration.md](../provider-test-migration.md)'s message row. Each SDK now has a README
   too ([TypeScript](../../sdks/typescript/README.md), [JVM](../../sdks/jvm/README.md),
   [Rust](../../sdks/rust/README.md)), saying how to install it and with a consumer and a provider test.
5. **Message plus multipart is not documented** — *a gap, closed.* The conformance case
   `live/multipart-message` records a bundle-like message, its body written with `content` over the
   `{ "<part>": [{ headers, filename, body }] }` document and its boundary pinned on `contentType`, and
   pins the bytes the test is handed and the contract written; all three SDKs pass it. Each SDK's
   `STYLE.md` has the same example, consumer and producer side, in its own spelling
   ([TypeScript](../../sdks/typescript/STYLE.md#builder-ergonomics),
   [JVM](../../sdks/jvm/STYLE.md#builder-ergonomics), [Rust](../../sdks/rust/STYLE.md#builder-ergonomics)).
6. **`regex()` refuses flags** — *as designed; could be relaxed.* `i`, `m` and `s` could be written
   into the pattern as `(?ims)` without changing what it means, and `g` and `y` dropped, since neither
   changes whether a value matches. That is a change to the behavioural specification first. Low
   priority.
7. **The example's header order and case** — *cosmetic.* The multipart component lowercases every part
   header and writes `content-disposition` first (`write_part` in `engine/component-multipart`).
   Keeping the case and order as declared would bring the example closer to Drift's bytes. Matching
   is unaffected. Low priority.
8. **The unexplained `None`** — *not Janus.* pact_models' `OptionalBody::value_as_string` returns
   `None` unless the body's content type is text, and `multipart/form-data` is not. Use `value()`.
9. **Release files, and the engine fetched on first use** — *as designed until the SDKs graduate*
   ([ADR 0060](../decisions/0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md)).
   In CI, cache `JANUS_ENGINE_CACHE`, or name a binary fetched beforehand with `JANUS_ENGINE`, and
   the test run reaches no network.
10. **Published as `specification: "pact"`** — *as designed*
    ([ADR 0011](../decisions/0011-contracts-as-self-identifying-json-documents.md) decision 6, S4.3b):
    a broker that does not advertise `pb:publish-janus-contracts`, PactFlow today among them, is sent
    `pact`. Two consequences: PactFlow will not render the contract, and anything it triggers that
    reads a pact (a webhook's build running today's verifier, say) has to run `janus verify` instead.
11. **A changed boundary fails with a misleading message** — *a defect in the engine.* A Janus
    contract's slot is decoded as the contract declares it, parameters included, and the
    `content-type-differs` warning compares types without their parameters, so a boundary that
    differs is neither used nor reported. A v1–v4 pact already decodes a reply under its own label,
    "because its boundary is its own" ([ADR 0040](../decisions/0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md)
    decision 5). Fixed by S6.11
    ([ADR 0133](../decisions/0133-split-a-multipart-arrival-at-the-boundary-it-is-labelled-with.md)):
    a multipart slot labelled with a boundary is split at it, and an unlabelled one that does not split
    says which boundary it was split at and which its body has. Drift's provider test labels the bundle
    (`ProducedMessage::content_type`), so it now passes with another boundary. To keep the boundary
    fixed, as PactFlow's parser needs, pin it in the consumer test, on the message's `contentType`
    metadata.
12. **A missing part gives a cascade of errors** — *fixed by S6.12*
    ([ADR 0134](../decisions/0134-report-an-absent-value-once-whatever-its-shape-checks-under-it.md)).
    An absent value is one mismatch, whose `folded` counts the checks under it that found it absent
    too, and the report says it in one line: `$.message.body.coverage: Expected an array but got
    <absent> (10 more checks under it failed for the same reason)`. The verdict and the executed plan
    are unchanged. The fix is in the mismatch list, not only the report, so every SDK's result and a
    published verification carry one mismatch too.
13. **The contract reaches the provider by hand** — *solved already.* `janus publish *.janus.json
    --broker-base-url …` publishes it, and the provider test reads it with
    `Source::broker(json!({ "broker-url": …, "provider": …, … }))`.
14. **A git dependency** — *as designed until the Rust SDK graduates into pact-reference*
    ([ADR 0128](../decisions/0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md)).

What follows, in order: 11, then 5 and 4, then 12 (all four done), then 2's component (S6.13, done); 1 and the rest of 2 are staged-plan items S6.1b and S6.14.
