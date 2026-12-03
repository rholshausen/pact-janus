# 0119 — A contributed point narrows its operator's members, and a declared generator's value is checked against its shape

- **Status**: accepted; amends [ADR 0104](0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md) decisions 1 and 3; decision 1 is amended by [ADR 0122](0122-a-built-in-component-answers-component-hello-and-an-embedding-registers-it-by-its-handshake.md),
  under which a declared `pact` is a name conflict
- **Date**: 2026-12-01
- **Plan tasks**: S5.9 (generators and variant dimensions from a declared component); S5.14, which builds
  on decision 1
- **Evidence**: [ADR 0104](0104-the-component-interface-is-generally-available-for-content-and-matcher-components-over-wasm.md)
  decision 3, whose refusals of `generators` and `variant-facet` this lifts;
  [ADR 0048](0048-carry-generators-on-shapes-and-fill-fresh-values-where-a-value-is-produced.md),
  [ADR 0085](0085-name-a-generator-in-the-dsl-on-the-value-it-produces-and-refuse-one-nothing-provides-when-the-interaction-is-added.md),
  [ADR 0100](0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md);
  component-interfaces spec §7.3 and §7.4, shape-language spec §6 and §7, variant-semantics spec §2.1,
  §3.1 and §5.2

## Context

A matcher component may contribute generators (`generator/generate`) and say which dimensions an operator
adds to the variant space (`matcher/variant-space`). Both are specified, no engine calls either on a
declared component, and a handshake declaring one fails to load.

Generators need little design: a shape already names one, and the engine already fills what it names.
Dimensions need more. The specification says what a component answers (ids, ordered points, a default and
gates) and stops there. For a core operator, the engine knows what each point produces and how it narrows
the match. It knows neither for a component's operator, whose meaning is opaque to it (shape spec §3.5).
If it selected a contributed point and did nothing else, every variant would serve the node's one example
and match the whole operator. The contract would then record points that nothing demonstrated.

A verifier meets the same question later. It pins each variant from its recorded assignment, perhaps
with another version of the component, and a pin it cannot honour must not become an unpinned match.

## Decision

1. **A shape names a declared generator as it names `pact:Uuid`.** The engine finds it by its namespace
   among the generators the scope's handshakes contribute, wherever it fills a fresh value. A handshake
   that contributes generators without implementing `matcher` fails to load as `component-invalid`. So
   does one from a component named `pact`, whose generators would be the built-in ones' namesakes.
2. **A declared generator's value is checked against its node's shape**, pinned to the variant. A value is
   filled into a document before its slot is encoded, so it may be in either of two forms: the shape's own
   (`7` for an `integer`), or the one the slot's content decodes to (`"7"` in CSV, where `integer` is
   `csv:integer`). So the node is compiled with the slot's substitutions and without them, and a value
   that either plan admits is accepted. One that both reject is the component's error. It is never served or sent: the recorded value stays, and
   the failure is reported as any generator's is (ADR 0034 decision 5), never as a failed test. The built-in `pact` generators are
   not checked, since a v1–v4 pact may pair a generator with a rule its values do not meet, and that
   pact's verdict must not change.
3. **The engine asks `matcher/variant-space` only for an operator whose handshake declares a
   `variant-facet`**, once for each node that uses it: when a consumer session adds the interaction, and
   when a verification prepares it. The answer must be the same each time for the same node and path. A
   handshake that declares a facet without implementing `matcher`, or without contributing an action of
   the operator's name, fails to load as `component-invalid`.
4. **A contributed point may carry `members` and `value`.** `members` is an object laid over the
   operator's own members while the point is selected, and it narrows what the operator admits. `value` is
   what the node produces. So the compiler emits the operator's own action, with the same single argument,
   and that argument is the narrowed members. `explain` shows what was pinned, and `matcher/apply` does
   not change. `members` is a new optional member of the variant-space document's point.
5. **Several active dimensions apply in the order the component gave them.** A later one's `members` are
   laid over an earlier one's, and the last `value` is the one produced. With no `value`, the node's
   example is. Each produced value must be admitted by the operator narrowed the same way, so a component
   whose points do not combine is found out before a variant is served, as its own error.
6. **The engine checks each dimension set before using it.** Every dimension must have:
   - the operator's declared facet;
   - a path that is the node's own or is below it, and the id `<path>#<facet>`, unique in the interaction;
   - two or more uniquely named points, its default among them;
   - gates that name points of dimensions earlier in the same answer and form a forest.

   A set that breaks one of these is `interaction-invalid`, naming the operator. The engine adds the gates
   that enclose the node, which the component is not told about. Point order is minimal to maximal, so the
   boundary variants take the first and last points (component-interfaces spec §7.4).
7. **A verifier refuses a recorded point that its component no longer declares.** The variant fails with
   an error naming the dimension and the point. Compiling it unpinned would verify less than the contract
   records. A contract still records only the shape as written, the assignment and the values.

## Alternatives considered

- **Pass the selected points to `matcher/apply`.** This adds a second argument to an action whose one
  argument is normative (ADR 0100 decision 4). Every component would have to interpret assignments while
  matching, and a plan would show a point's name rather than what it means.
- **Add an operation that produces a value for an assignment.** It would let independent dimensions on one
  node combine freely. It is also a second source of truth for what a point means, beside the one that
  matches, and no component needs it yet. It can be added within v1 if one does.
- **Let a point carry a whole replacement shape.** Core operators in that shape would bring dimensions and
  gates of their own, which would have to be reconciled with the ones the component returned.
- **Produce a point's value with `generator/generate`.** Generated values are fresh, while a contract
  records the same bytes each time (ADR 0048).
- **Have the verifier use the recorded assignment without asking the component.** An assignment holds
  names. What a point narrows is the component's to say, and provider-state bindings need the whole space.

## Consequences

- A component adds a dimension by describing narrower forms of its own operator, which its action already
  checks. An operator that declares no facet costs no call, and its plans are unchanged.
- What a point means becomes part of what a published component may not change (component-interfaces spec
  §12.2). Removing or renaming one needs a new operator or a new major version, and decision 7 makes a
  break visible.
- Independent dimensions on one node work only when the last `value` is admitted under every combination
  of their points. A component that needs more is the tripwire for the operation rejected above.
- A pact plugin's field-level generator can become a declared generator. Its contract form is S5.14.
