# Decision log

Architecture Decision Records for Pact Janus. Every [gate] in the project plan and every contested
design choice lands here. An accepted ADR is not re-litigated in code review or implementation — write a
superseding ADR instead.

## Process

- Copy `template.md` to `NNNN-short-kebab-title.md` (next free number, zero-padded).
- Status flow: **proposed** → **accepted** | **rejected**; later **superseded by NNNN** if replaced.
- Keep ADRs short: context, decision, consequences, evidence. Link spike `FINDINGS.md` files and plan
  task numbers rather than restating them.
- Decisions that belong to the Pact community (naming, governance, funding, deprecation timelines) do
  **not** get ADRs here — they get framed in the Phase 9 report.

## Index

| ADR | Title | Status |
|---|---|---|
| [0001](0001-record-decisions-as-adrs.md) | Record decisions as ADRs | accepted |
| [0002](0002-document-first-protocol-over-frozen-pipes.md) | Define the protocol as schema-governed JSON documents over frozen byte-pipes | accepted |
| [0003](0003-embedding-priority-per-language.md) | Ship dual engine artifacts; set embedding priority per SDK language | superseded by 0023 |
| [0004](0004-fork-v2-engine-as-kernel.md) | Fork the pact-reference v2 matching engine as the kernel starting point | accepted |
| [0005](0005-poll-based-event-delivery.md) | Poll-based event delivery on all pipes; push as a negotiated stdio capability | accepted |
| [0006](0006-bytes-in-the-document-model-and-negotiated-frame-encoding.md) | Model bytes explicitly; make frame encoding a negotiated axis with JSON as the baseline | accepted |
| [0007](0007-shapes-denote-value-sets.md) | Define a shape by the set of values it admits, over a domain that includes absence | accepted |
| [0008](0008-deterministic-pairwise-variant-sampling.md) | Select variants by a named, deterministic pairwise algorithm, and fail rather than truncate | accepted |
| [0009](0009-variant-bound-provider-state-parameters.md) | Bind provider-state parameters to variants in a separate member; an unproducible state fails | accepted |
| [0010](0010-plans-are-renderings-the-grammar-is-the-record.md) | Treat plans as renderings and the grammar as the record; version them accordingly | accepted |
| [0011](0011-contracts-as-self-identifying-json-documents.md) | Record contracts as a single self-identifying JSON document, named and versioned independently of the Pact specification | accepted (decision 4 superseded by 0018) |
| [0012](0012-one-interface-two-bindings.md) | Define components as the engine protocol's frames turned around, and give the interface two bindings | accepted |
| [0013](0013-component-hosting-is-an-embedding-capability.md) | Make component hosting a negotiated embedding capability, and distribute out-of-tree components as digest-pinned OCI artifacts | accepted |
| [0014](0014-hooks-are-resolved-configuration-not-callbacks.md) | Declare hooks in configuration a loader resolves; the engine receives values, never callbacks, paths or templates | accepted |
| [0015](0015-quickjs-as-the-scripted-hook-runtime.md) | Make QuickJS the scripted-hook runtime, with the hook context as a script's entire capability surface | accepted |
| [0016](0016-subsumption-defaults-to-warn-with-mandatory-reason-exemptions.md) | Subsumption defaults to warn, not block; exemptions require a reason and are scoped by field, interaction or consumer | accepted |
| [0017](0017-sdk-conformance-is-suite-passing-not-prose-matching.md) | SDK conformance is defined by the shared suite passing against a pinned engine, not by matching another SDK's implementation | accepted; amended by 0076 |
| [0018](0018-canonical-contract-bytes-are-compact-not-pretty-printed.md) | Write Janus contracts as compact JSON; canonical form carries no formatting promise, and a reader must not assume one of its input | accepted |
| [0019](0019-an-sdk-refuses-what-it-cannot-spell-and-stops-when-the-engine-does.md) | Refuse at the call what an SDK cannot spell the same way in every language, write what it can, and fail a run at once when the engine errors | accepted |
| [0020](0020-a-content-slots-type-is-declared-on-the-interaction.md) | Declare a content slot's type on the interaction, beside its parts, not inside them | accepted |
| [0021](0021-a-component-artifact-is-its-own-type-and-a-pin-is-fetched-by-digest.md) | Distribute a component as its own OCI artifact type, described by its handshake, and fetch a pin by digest alone | accepted; amended by 0052 (decision 1 superseded by 0098) |
| [0022](0022-a-fragment-replaces-its-slots-plan-and-declares-a-grammar-the-engine-says-it-reads.md) | A plan fragment replaces its slot's plan, declares a grammar the engine says it reads, and is checked before anything runs | accepted (decisions 1, 3, 4 and 6 superseded by 0100) |
| [0023](0023-the-subprocess-is-the-primary-embedding-and-wasm-serves-offline-operations.md) | Make the subprocess every SDK's primary embedding, and WASM the embedding for offline operations | accepted (decision 5 extended by 0062) |
| [0024](0024-request-dimensions-stay-pinned-and-a-cardinality-point-matches-a-region.md) | Keep request dimensions pinned, and match a cardinality point as a region | accepted |
| [0025](0025-a-provider-shape-entry-may-select-interactions-by-operation.md) | Let a provider-shape entry select the interactions it is about by operation | accepted |
| [0026](0026-every-plan-action-is-namespaced-and-core-namespaces-are-reserved.md) | Namespace every plan action, and reserve the core families as namespaces | accepted (implemented as plan grammar v1, staged plan S0.1) |
| [0027](0027-build-in-the-prototype-repository-and-graduate-sdks-into-their-existing-repositories.md) | Build in the prototype's repository, and graduate SDKs into their existing repositories | accepted |
| [0028](0028-change-files-decide-a-releases-version-and-merging-their-pull-request-releases.md) | Decide a release's version with change files, and release by merging the pull request that consumes them | accepted (decision 9 extended by 0030; decision 1 amended by 0060) |
| [0029](0029-attest-what-a-release-built-and-let-an-sdk-verify-the-digest-it-pins.md) | Attest what a release built, and let an SDK verify the digest it pins | accepted |
| [0030](0030-a-release-carries-the-sdk-gates-and-the-executable-specification.md) | A release carries the SDK gates and the executable specification they run against | accepted (its list of files amended by 0112) |
| [0031](0031-rename-by-a-rehearsed-rewrite-and-read-persisted-identifiers-under-every-spelling.md) | Rename by a rehearsed rewrite, and read persisted identifiers under every spelling | accepted |
| [0032](0032-speak-to-the-broker-through-protocol-operations-backed-by-a-native-host-capability.md) | Speak to the Pact Broker through protocol operations backed by a native host capability | accepted |
| [0033](0033-count-a-runs-variants-per-source-document-in-its-summary.md) | Count a run's variants per source document in its summary | accepted |
| [0034](0034-apply-a-pacts-request-generators-through-a-generator-component-fed-by-state-values.md) | Apply a pact's request generators through a generator component, fed by provider-state values | accepted |
| [0035](0035-reach-providers-and-brokers-through-one-async-http-client-configured-by-one-document.md) | Reach providers and brokers through one async HTTP client, configured by one document | accepted (decision 2 amended by 0062) |
| [0036](0036-read-text-bodies-through-a-text-component-and-unclaimed-bodies-as-bytes.md) | Read text bodies through a text component, and bodies no component claims as bytes | accepted |
| [0037](0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md) | Carry member order through the engine, and decide nothing by it | accepted |
| [0038](0038-read-form-bodies-as-a-query-string-through-a-built-in-form-component.md) | Read form bodies as a query string, through a built-in form component | accepted |
| [0039](0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md) | Read XML bodies by element name, through a built-in XML component | accepted; decision 2 amended by 0075 |
| [0040](0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md) | Read multipart bodies by part name, through a built-in multipart component | accepted (decision 3 superseded by 0103) |
| [0041](0041-refuse-a-filter-that-names-no-recorded-variant-and-report-a-narrowed-run-as-filtered.md) | Refuse a filter that names no recorded variant, and report a narrowed run as filtered | accepted |
| [0042](0042-compile-the-collection-rules-of-a-v1-v4-pact-as-todays-verifier-applies-them.md) | Compile the collection rules of a v1–v4 pact as today's verifier applies them | accepted (its reading of `EachValue` and that part of decision 2 superseded by 0107) |
| [0043](0043-check-a-pacts-content-type-once-on-the-header.md) | Check a pact's Content-Type once, on the header | accepted |
| [0044](0044-reach-a-hook-endpoint-as-a-provider-is-and-try-a-state-call-three-times.md) | Reach a hook endpoint as a provider is, and try a state call three times | accepted |
| [0045](0045-refuse-an-interaction-that-needs-a-pact-plugin-by-name-and-verify-the-rest.md) | Refuse an interaction that needs a pact plugin by name, and verify the rest | accepted (decision 1 amended by 0116) |
| [0046](0046-ask-a-provider-for-a-message-through-produce-message-and-let-the-transport-name-its-parts.md) | Ask a provider for a message through `produce-message`, and let the transport name its parts | accepted |
| [0047](0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md) | Upgrade a body into its component's document, and check its type on the header | accepted; amended by 0048 |
| [0048](0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md) | Carry generators on shapes, and fill fresh values where a value is produced | accepted |
| [0049](0049-match-a-content-type-against-the-arrivals-own-octets-and-labels.md) | Match a content type against the arrival's own octets and labels | accepted; extended by 0077 |
| [0050](0050-explain-compiles-what-a-run-compiles-and-runs-captured-values.md) | `explain` compiles what a run compiles, and runs captured values | accepted |
| [0051](0051-leave-pending-out-of-the-contract-and-let-upgrade-exclude-pending-interactions.md) | Leave pending out of the contract, and let upgrade exclude pending interactions | accepted |
| [0052](0052-declare-a-components-registry-credential-in-its-source.md) | Declare a component's registry credential in its source | accepted |
| [0053](0053-take-todays-verifier-options-where-they-mean-what-they-did.md) | Take today's verifier options where they mean what they did | accepted |
| [0054](0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md) | Carry an error's causes as a chain, and mark display text with segments beside it | accepted |
| [0055](0055-verify-a-provider-in-a-test-through-the-run-with-handlers-as-loopback-hooks.md) | Verify a provider inside a test through the protocol's run, with handlers as loopback hooks and the configuration loaded by the engine's host | accepted |
| [0056](0056-provider-test-integrations-message-producers-a-junit-extension-and-a-pact-js-shaped-verifier.md) | Provider test integrations: message producers as loopback hooks, a JUnit 5 extension that reports each interaction, and a pact-js-shaped `Verifier` | accepted |
| [0057](0057-the-http-component-runs-http-status-class-as-an-in-tree-matcher.md) | The HTTP component runs `http:status-class`, as a matcher compiled into the embedding | accepted (decision 2 amended by 0122) |
| [0058](0058-a-provider-state-no-hook-sets-up-is-a-warning-or-a-failure-by-choice.md) | A provider state no hook sets up is a warning, or a failure when the run asks | accepted; decision 3 in part superseded by 0059 |
| [0059](0059-the-engine-writes-a-verification-runs-report.md) | The engine writes a verification run's report, and every client prints it | accepted |
| [0060](0060-release-each-sdk-as-files-on-a-github-release-of-its-own-and-fetch-its-pinned-engine.md) | Release each SDK as files on a GitHub release of its own, and fetch its pinned engine on first use | accepted |
| [0061](0061-the-engines-logs-are-the-runtimes-own-set-and-shown-by-its-logging-configuration.md) | The engine's logs are the runtime's own, set and shown by its logging configuration | accepted |
| [0062](0062-run-the-engines-background-work-on-threads-its-embedding-provides-and-serve-mocks-with-hyper.md) | Run the engine's background work on threads its embedding provides, and serve mocks with hyper | accepted |
| [0063](0063-carry-a-contract-across-the-engine-boundary-as-its-text-and-pin-how-numbers-are-written.md) | Carry a contract across the engine boundary as its text, and pin how numbers are written | accepted |
| [0064](0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md) | Report each variant's test verdict to the engine, and answer with the variant's result | accepted |
| [0065](0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md) | Let the engine's host write and merge contract files, in identity order | accepted |
| [0066](0066-let-a-compatibility-facade-submit-todays-builder-calls-and-convert-them-as-upgrade-does.md) | Let a compatibility facade submit today's builder calls, and convert them as `upgrade` does | accepted |
| [0067](0067-record-a-message-as-an-emissive-interaction-and-hand-it-to-the-test-when-nothing-delivers-it.md) | Record a message as an emissive interaction, and hand it to the test when nothing delivers it | accepted |
| [0068](0068-build-a-message-with-its-own-builder-and-hand-the-closure-the-message-in-place-of-a-mock.md) | Build a message with its own builder, and hand the closure the message in place of a mock | accepted |
| [0069](0069-keep-an-arming-until-its-variant-is-reported-and-give-an-arrival-to-the-arming-it-matches-best.md) | Keep an arming until its variant is reported, and give an arrival to the arming it matches best | accepted (amended by 0117 for a kind that hosts its own mock) |
| [0070](0070-port-pact-jvms-java-dsl-into-the-facade-and-submit-what-it-builds-as-ffi-calls.md) | Port pact-jvm's Java DSL into the facade, and submit what it builds as `pact_ffi` calls | accepted (decisions 2, 5 and 6 amended by 0118) |
| [0071](0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md) | Compare a `Content-Type` as a media type, with the HTTP component's `http:media-type` | accepted |
| [0072](0072-read-a-numbers-kind-from-how-it-is-written.md) | Read a number's kind from how it is written | accepted |
| [0073](0073-name-a-rule-nobody-implements-as-the-pact-components-operator-and-fail-by-it.md) | Name a rule nobody implements as the `pact` component's operator, and fail by it | accepted |
| [0074](0074-redact-credentials-from-what-the-engine-records-and-reports.md) | Redact credentials from what the engine records and reports | accepted |
| [0075](0075-keep-xml-text-as-written-beside-the-text-todays-verifier-reads.md) | Keep XML text as written, beside the text today's verifier reads | accepted |
| [0076](0076-write-a-facades-conformance-cases-as-tests-in-its-own-language.md) | Write a facade's conformance cases as tests in its own language, and read its verdicts from its migration note | accepted; extended by 0078 |
| [0077](0077-match-a-multipart-parts-content-type-against-its-own-label.md) | Match a multipart part's content type against its own label | accepted |
| [0078](0078-run-a-test-framework-integrations-conformance-cases-in-a-project-of-their-own.md) | Run a test-framework integration's conformance cases in a project of their own, through the framework's own runner | accepted |
| [0079](0079-keep-each-likes-minimum-at-one-and-exercise-a-list-that-may-be-empty-with-an-element-first.md) | Keep `each-like`'s minimum at one, and exercise a list that may be empty with an element first | accepted |
| [0080](0080-write-an-exclusion-on-the-interaction-as-its-own-sampling-policy.md) | Write an exclusion on the interaction, as its own sampling policy | accepted |
| [0081](0081-write-a-correlation-the-consumer-relies-on-as-a-one-of-and-split-a-provider-object-by-its-discriminator.md) | Write a correlation the consumer relies on as a `one-of`, and split a provider object by its discriminator | accepted |
| [0082](0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md) | Compare a list-valued header as its elements, when the contract says it is a list | accepted |
| [0083](0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md) | Compare `Accept` and `Content-Type` as media types, and every other header's parameters as text | accepted |
| [0084](0084-tell-what-the-mock-made-of-each-request-while-the-test-runs-and-make-each-variant-a-test-where-the-framework-can.md) | Tell what the mock made of each request while the test runs, and make each variant a test where the framework can | accepted |
| [0085](0085-name-a-generator-in-the-dsl-on-the-value-it-produces-and-refuse-one-nothing-provides-when-the-interaction-is-added.md) | Name a generator in the DSL on the value it produces, and refuse one nothing provides when the interaction is added | accepted |
| [0086](0086-record-a-provider-shape-from-the-providers-own-tests-by-the-operation-each-test-names.md) | Record a provider shape from the provider's own tests, by the operation each test names | accepted |
| [0087](0087-compare-the-built-in-components-operators-by-their-own-matchers-and-a-compare-each-declares.md) | Compare the built-in components' operators by their own matchers, and a `compare` each declares | accepted (decision 1 amended by 0122) |
| [0088](0088-derive-a-provider-shape-from-openapi-with-janus-derive-and-report-every-mapping-that-loses-something.md) | Derive a provider shape from OpenAPI with `janus derive`, and report every mapping that loses something | accepted |
| [0089](0089-scope-a-subsumption-policy-and-its-exemptions-by-the-provenance-of-the-shape-a-finding-came-from.md) | Scope a subsumption policy and its exemptions by the provenance of the shape a finding came from | accepted |
| [0090](0090-name-a-messages-operation-by-the-message-itself-and-record-it-as-produce-message-hooks-produce-it.md) | Name a message's operation by the message itself, and record it as `produce-message` hooks produce it | accepted |
| [0091](0091-derive-a-message-producers-shape-from-asyncapi-selected-by-the-values-its-messages-fix.md) | Derive a message producer's shape from AsyncAPI, selected by the values its messages fix | accepted |
| [0092](0092-decide-in-a-broker-through-the-engines-wasm-component-and-refuse-to-start-without-it.md) | Decide in a broker through the engine's WASM component, and refuse to start without it | accepted |
| [0093](0093-publish-and-fetch-provider-shapes-and-reports-through-the-engines-broker-client-found-by-the-links-a-broker-advertises.md) | Publish and fetch provider shapes and reports through the engine's broker client, found by the links a broker advertises | accepted |
| [0094](0094-hold-what-a-transport-kind-declares-apart-from-the-transport-so-an-embedding-with-none-can-record-it.md) | Hold what a transport kind declares apart from the transport, so an embedding with none can record it | accepted |
| [0095](0095-recompute-a-missing-report-for-the-pair-a-broker-is-asked-about-in-its-wasm-engine-and-never-a-whole-fleet-at-once.md) | Recompute a missing report for the pair a broker is asked about, in its WASM engine, and never a whole fleet at once | accepted |
| [0096](0096-narrow-the-entries-a-check-tries-by-what-each-selector-fixes-and-a-prefix-an-operator-declares.md) | Narrow the entries a check tries by what each selector fixes, and a prefix an operator declares | accepted |
| [0097](0097-record-each-declared-component-a-session-or-run-loaded-by-the-digest-a-declaration-would-pin.md) | Record each declared component a session or run loaded, by the digest a declaration would pin | accepted |
| [0098](0098-accept-a-component-published-in-the-cncf-wasm-layout-recognised-by-the-pipe-its-config-says-it-exports.md) | Accept a component published in the CNCF Wasm layout, recognised by the pipe its config says it exports | accepted |
| [0099](0099-verify-a-components-sigstore-signature-found-as-an-oci-referrer-against-the-signer-its-declaration-names.md) | Verify a component's Sigstore signature, found as an OCI referrer, against the signer its declaration names | accepted |
| [0100](0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md) | A content component says what a value operator means for its type, and the engine compiles every slot | accepted |
| [0101](0101-a-slot-that-cannot-be-decoded-fails-at-the-slot-a-decodes-losses-are-warnings-and-encode-is-given-the-shape.md) | A slot that cannot be decoded fails at the slot, a decode's losses are warnings, and encode is given the shape | accepted |
| [0102](0102-a-check-loads-the-components-a-project-declares-and-compares-their-operators-as-their-handshakes-declare.md) | A check loads the components a project declares, and compares their operators as their handshakes declare | accepted |
| [0103](0103-a-content-component-asks-for-embedded-content-in-its-answer-and-the-registry-decodes-it.md) | A content component asks for embedded content in its answer, and the registry decodes it | accepted |
| [0104](0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md) | The component interface is generally available for content and matcher components over WASM | accepted (decisions 1 and 3 amended by 0119 and 0121) |
| [0105](0105-run-each-components-conformance-cases-through-every-binding-it-is-reached-by.md) | Run each component's conformance cases through every binding it is reached by | accepted |
| [0106](0106-bridge-pact-plugins-through-a-child-process-that-speaks-the-subprocess-binding.md) | Bridge pact-plugins through a child process that speaks the subprocess binding | accepted (who declares a bridge, decision 5, refined by 0110) |
| [0107](0107-apply-the-rules-below-an-eachvalue-matcher-as-the-verifier-pinned-at-1-5-0-does.md) | Apply the rules below an `eachValue` matcher, as the verifier pinned at 1.5.0 does | accepted |
| [0108](0108-a-subprocess-component-is-a-program-and-its-arguments-and-its-process-is-the-unit-of-recreation.md) | A subprocess component is a program and its arguments, and its process is the unit of recreation | accepted (decisions 5 and 7 amended by 0121) |
| [0109](0109-a-bridged-plugins-content-matcher-is-one-compare-contents-action-and-its-catalogue-a-handshake-capability.md) | A bridged plugin's content matcher is one compare-contents action, and its catalogue a handshake capability | accepted |
| [0110](0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md) | A v1–v4 plugin body compiles to its bridge's compare-contents, and one node reports each mismatch it found | accepted (decision 6 refined for the SDKs by 0112; decision 5's `rules` narrowed by 0113; decision 3 amended by 0116) |
| [0111](0111-a-plugin-transports-exchange-is-one-send-and-its-verdict-a-reply-the-bridges-action-reads.md) | A plugin transport's exchange is one send, and its verdict a reply the bridge's action reads | accepted (decisions 2 and 5 amended by 0114) |
| [0112](0112-release-janus-plugin-bridge-with-the-engine-and-let-a-verifier-find-it-where-it-is-named.md) | Release janus-plugin-bridge with the engine, and let a verifier find it where it is named | accepted |
| [0113](0113-a-plugins-field-level-rule-and-generator-are-its-bridges-match-field-and-generate-field-on-one-value.md) | A plugin's field-level rule and generator are its bridge's match-field and generate-field, on one value | accepted |
| [0114](0114-a-transport-may-prepare-the-request-hooks-see-and-a-send-may-answer-with-output.md) | A transport may prepare the request hooks see, and a send may answer with output | accepted |
| [0115](0115-a-contract-records-a-plugin-interaction-as-its-bridges-operators-and-names-its-plugins.md) | A contract records a plugin interaction as its bridge's operators, and names its plugins | accepted (decision 6 amended by 0116) |
| [0116](0116-a-plugin-owns-what-its-bridge-claims-and-a-mock-has-it-fill-its-own-bodies.md) | A plugin owns what its bridge claims, and a mock has it fill its own bodies | accepted |
| [0117](0117-a-plugin-transports-mock-is-started-with-what-it-serves-and-judged-once-as-it-stops.md) | A plugin transport's mock is started with what it serves, and judged once, as it stops | accepted (decision 5 amended by 0118) |
| [0118](0118-set-up-a-plugins-contents-as-the-library-that-asked-does-and-name-a-plugin-without-its-version.md) | Set up a plugin's contents as the library that asked does, and name a plugin without its version | accepted |
| [0119](0119-a-contributed-point-narrows-its-operators-members-and-a-declared-generators-value-is-checked-against-its-shape.md) | A contributed point narrows its operator's members, and a declared generator's value is checked against its shape | accepted (decision 1 amended by 0122) |
| [0120](0120-a-plugins-generators-are-generators-its-bridge-contributes-on-the-shape-they-fill.md) | A plugin's generators are generators its bridge contributes, on the shape they fill | accepted |
| [0121](0121-a-declared-component-runs-hooks-at-the-points-its-handshake-declares-changing-only-what-both-declarations-allow.md) | A declared component runs hooks at the points its handshake declares, changing only what both declarations allow | accepted (decision 3 amended by 0122) |
| [0122](0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md) | A built-in component answers `component/hello`, and an embedding registers it by its handshake | accepted |
| [0123](0123-a-protobuf-body-is-read-by-a-declared-component-with-the-descriptors-the-consumers-contract-records.md) | A protobuf body is read by a declared component, with the descriptors the consumer's contract records | accepted |
| [0124](0124-incubate-a-rust-sdk-that-spawns-the-engine-with-bindings-typify-generates.md) | Incubate a Rust SDK that spawns the engine, with bindings typify generates | accepted |
| [0125](0125-a-conformance-report-names-the-primitives-its-sdk-does-not-implement-and-a-rust-subjects-tests-compile-one-by-one.md) | A conformance report names the primitives its SDK does not implement, and a Rust subject's tests compile one by one | accepted |
| [0126](0126-a-rust-verification-runs-on-a-thread-of-its-own-and-its-handlers-on-the-callers.md) | A Rust verification runs on a thread of its own, and its handlers on the caller's | accepted |
| [0127](0127-a-rust-suite-is-a-test-files-shared-janus-finalised-when-its-process-exits.md) | A Rust suite is a test file's shared `Janus`, finalised when its process exits | accepted |
| [0128](0128-release-the-rust-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md) | Release the Rust SDK on a GitHub release of its own, depended on through its tag | accepted |
| [0129](0129-port-pact-consumers-builders-over-pact-models-and-serve-their-pact-from-an-engine-session.md) | Port pact_consumer's builders over pact_models, and serve their pact from an engine session | accepted |
| [0130](0130-hand-pact-consumers-messages-to-the-test-as-the-engine-serves-them.md) | Hand pact_consumer's messages to the test as the engine serves them | accepted |
| [0131](0131-set-up-pact-consumers-plugin-contents-in-the-engine-as-pact-consumer-does.md) | Set up pact_consumer's plugin contents in the engine, as pact_consumer does | accepted |
| [0132](0132-port-pact-verifiers-provider-api-over-the-rust-sdks-verifier.md) | Port pact_verifier's provider API over the Rust SDK's `Verifier` | accepted |
| [0133](0133-split-a-multipart-arrival-at-the-boundary-it-is-labelled-with.md) | Split a multipart arrival at the boundary it is labelled with | accepted |
| [0134](0134-report-an-absent-value-once-whatever-its-shape-checks-under-it.md) | Report an absent value once, whatever its shape checks under it | accepted |
| [0135](0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md) | Compare a ruled list's elements by index, and upgrade one whose elements differ by position | accepted |
| [0136](0136-read-yaml-bodies-through-a-built-in-yaml-component-by-the-core-schema.md) | Read YAML bodies through a built-in `yaml` component, by the core schema | accepted |
| [0137](0137-hold-an-unlabelled-reply-to-its-detected-type-and-a-ruled-body-to-having-content.md) | Hold an unlabelled reply to its detected type, and a ruled body to having content | accepted |
| [0138](0138-hold-a-message-to-its-contents-type-as-metadata-when-it-states-one.md) | Hold a message to its contents' type as metadata, when it states one | accepted |
| [0139](0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md) | Incubate a Ruby SDK that spawns the engine, with bindings the pipeline renders as views over a Hash | accepted |
| [0140](0140-finalise-a-ruby-suite-after-its-group-or-its-run-and-raise-a-blocks-failed-expectations-inside-it.md) | Finalise a Ruby suite after its group or its run, and raise a block's failed expectations inside it | accepted |
| [0141](0141-release-the-ruby-sdk-on-a-github-release-of-its-own-depended-on-through-its-tag.md) | Release the Ruby SDK on a GitHub release of its own, depended on through its tag | accepted |
| [0142](0142-put-the-pact-gems-2x-api-over-the-ruby-sdk-as-its-ffi-calls.md) | Put the pact gem's 2.x API over the Ruby SDK, submitting its FFI calls | accepted |
| [0143](0143-port-the-pact-gems-provider-tests-over-the-ruby-sdks-verifier.md) | Port the pact gem's provider tests over the Ruby SDK's `Verifier` | accepted |
| [0144](0144-apply-a-v1-v4-rule-about-text-to-a-json-values-text.md) | Apply a v1–v4 rule about text to a JSON value's text, and require text in the contract | accepted |
| [0145](0145-detect-a-v1-v4-content-type-from-the-octets-alone.md) | Detect a v1–v4 `contentType` from the octets alone, and read every other type rule as today reads its value | accepted |
| [0146](0146-detect-a-contracts-content-type-beyond-json-and-read-octet-stream-as-no-type.md) | Detect a contract's content type beyond JSON, and read `application/octet-stream` as no type | accepted |

## Decision backlog

Known decisions waiting on evidence, seeded from the RFC's unresolved questions and the project plan.
Each becomes a numbered ADR when its inputs are ready (feeding task in brackets):

- Upstream Pact Broker support for a `janus` specification value — a PR series, not an allowlist
  edit (ADR 0011 decision 6; scoped in the [format review](../prototype/contract-file-format-review.md) §8.4)
- Adopting a binary frame encoding (CBOR the leading candidate) — held open as a capability by
  ADR 0006, waiting on benchmark evidence (task 1.7)
