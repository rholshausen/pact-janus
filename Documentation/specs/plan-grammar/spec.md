# Plan grammar and core action set specification (v1)

Plan task: **2.4**; grammar v1 by staged plan item **S0.1** ([ADR
0026](../../decisions/0026-every-plan-action-is-namespaced-and-core-namespaces-are-reserved.md)). Status: **final**.

A shape says what a value must be; a **plan** is what the engine actually executes to find out, and
what `explain` prints when someone asks why a match succeeded or failed. This document specifies the
node grammar, the value model, the core action set, the two text forms, how a shape compiles to a
plan, the golden-corpus format, and the versioning policy the RFC lists as an implementation unknown.

It is written against a working prototype rather than from nothing: [ADR
0004](../../decisions/0004-fork-v2-engine-as-kernel.md) forked the v2 matching engine from
pact-reference as the kernel's starting point, and §9 records exactly what this specification takes
from it and what it does not. The versioning decision is [ADR
0010](../../decisions/0010-plans-are-renderings-the-grammar-is-the-record.md).

The schemas under [`schemas/v1/`](schemas/v1/) are the **specified surface**, on the same terms as the
other Phase 2 designs': this prose defines their semantics, the schemas define their shapes, and they
follow the Engine Protocol's open-world authoring rules
([protocol spec §2.2](../engine-protocol/spec.md#22-open-world-authoring-rules)).

**Why this is v1, and what v0 was.** The prototype's grammar was `v0`: a real compatibility surface —
plugins authored fragments against it — that had had no external consumer, so calling it v1 would have
claimed a stability nobody had tested. Plan task 8.4 was the test. A third-party component contributed
fragments and actions, the versioning policy held, and one thing did not: v0 named its actions three
different ways, and a reader of `explain` could not tell a core action from a component's (ADR 0026).
v1 is v0 with that fixed and **nothing else changed** — every node kind, every result, every action's
meaning is the same, and only names differ. §4.7 is the whole difference, as a table an engine reads v0
documents by. [`schemas/v0/`](schemas/v0/) stays, as the record of what a v0 document is.

## Contents

1. [Scope and conformance](#1-scope-and-conformance)
2. [Plans](#2-plans)
3. [The text forms](#3-the-text-forms)
4. [The action set](#4-the-action-set)
5. [Compiling shapes to plans](#5-compiling-shapes-to-plans)
6. [Golden corpora](#6-golden-corpora)
7. [Versioning and stability](#7-versioning-and-stability)
8. [Errors](#8-errors)
9. [What this takes from the v2 engine](#9-what-this-takes-from-the-v2-engine)

Worked examples — the RFC's order payload compiled and executed, and a corpus case end to end — live
under [`examples/`](examples/), validated by `cargo test -p pact_janus_schema_compat`.

---

## 1. Scope and conformance

**MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT** and **MAY** are to be interpreted as described in
RFC 2119.

Conformance roles:

- A **compiler** turns an interaction specification (shapes, per design 2.2) or a v1–v4 pact
  (matching rules) into a plan.
- An **interpreter** executes a plan against resolved values and annotates it with results.
- A **renderer** prints a plan, executed or not, in the text forms of §3.
- A **component** contributes actions under its own namespace, and a content component may say which
  of them stands for a value operator under its content type (design [2.6](../component-interfaces/spec.md) owns the
  interface; this document owns what an action *is*, and §5.4 where a compiler emits one).

In scope: the node grammar, the value model, the core action set, the text forms, the shape→plan
compilation obligation, the corpus format, and versioning.

Out of scope, with owners:

| Question | Owner |
|---|---|
| the shapes a plan is compiled from, and `admits` | design [2.2](../shape-language/spec.md) |
| which variant a plan is compiled under, and how variants are selected | design [2.3](../variant-semantics/spec.md) |
| how a plan document crosses the engine boundary | design [2.1](../engine-protocol/spec.md) |
| how a component ships an action, and declares what it substitutes one for | design [2.6](../component-interfaces/spec.md) |
| the v1–v4 cascading and precedence semantics the legacy compiler implements | design 3.5 |
| generators — producing a value rather than matching one | designs [2.6](../component-interfaces/spec.md), 4.3 |
| what the CLI prints and which flags select it | design 5.5 |

## 2. Plans

### 2.1 Nodes

A plan is a tree. Every node has a **kind**, zero or more **children**, and — once executed — a
**result** (§2.3). The grammar defines eight kinds:

| Kind | Carries | Executes by |
|---|---|---|
| `container` | a label | executing its children; its result is their conjunction |
| `action` | a name (§4) | applying the named action to its children |
| `value` | a literal (§2.2) | yielding the literal |
| `resolve` | a path | resolving the path against the interaction context |
| `resolve-current` | a path | resolving the path against the current item on the iteration stack |
| `pipeline` | — | applying each child to the next, yielding the last; each child's value becomes the current item for the next |
| `splat` | — | executing its children and replacing itself with their results |
| `annotation` | text | nothing — it is not executable |

Two of those exist for reasons worth stating, because a reader will otherwise take them for
incidental. **`container` is what makes a plan inspectable**: it has no semantics beyond conjunction
and grouping, and it exists so that `explain` can print `:"query parameters"` above the nodes that
check them. Deleting containers would leave a plan that executes identically and explains nothing.
**`annotation` is not executable at all**, for the same reason: a plan is a document people read.

`splat` is the variadic escape: an action whose argument count depends on the value being matched —
every entry of an object, every element of an array — takes a `splat` child that expands at execution
time. `resolve-current` is its companion, addressing whatever the enclosing construct has made
current: the element a `flow:for-each`, or another action that runs a template on an array's elements
(`match:contains`, `legacy:array-contains`, `legacy:for-each-by-index`), is on, or the running value of a
`pipeline`. Nothing else makes anything current, and a `resolve-current` outside them is a compiler bug (§8).

There is no empty or null node kind. The forked engine has one as a Rust `Default`; it is an artifact
of the implementation language, not a concept in the grammar, and a node that means nothing has no
place in a document that gets printed.

### 2.2 Values

A `value` node carries a value from the **Engine Protocol's document model** (protocol spec §2.4) —
`null`, boolean, number, string, array, object, bytes — and nothing else, plus exactly one plan-only
kind:

- **`entry`**: a key paired with a value, which iteration over an object's members needs and which the
  document model has no term for.

That is the whole value model: seven document kinds plus `entry`. The forked engine has fourteen, and
the difference is the point of §9 — `json`, `xml`, multi-valued string maps and string lists are all
content- or transport-specific, and a kernel value model that names them has already lost the
argument B3 makes. A decoded JSON body *is* a document; a set of HTTP headers *is* an object whose
members are arrays of strings. Neither needs a kind of its own.

Bytes in a plan document use the protocol's bytes forms (protocol spec §2.4–2.5), so a plan carrying
a malformed payload round-trips through a frame like anything else.

An object value keeps its members in the order they were written, and the text forms (§3) print them
in that order, a captured value's included. Order is never compared: `match:equality` finds two objects
with the same members equal in any order (protocol spec §2.4,
[ADR 0037](../../decisions/0037-carry-member-order-through-the-engine-and-decide-nothing-by-it.md)).
And a compiler visits an object's members by name, so a plan does not change when its source is written
in another order.

### 2.3 Results

Executing a node produces one of three results:

| Result | Meaning |
|---|---|
| `ok` | the node succeeded and produced no value |
| `value` | the node succeeded and produced a value |
| `error` | the node failed, with a message and the path that located it |

An `error`'s path is **absolute**, and is where the value under test came from: the path of the
action's first child when it is a `resolve`, and when it is a `resolve-current`, the element or entry
that one addressed — `$.body.items[1].sku`, not `~>.sku`, and for an entry's `.key` or `.value`, the
entry's member, `$.body.prices.plum`. When the first child is itself an action, a `pipeline` or a
`splat`, the value under test was computed from that node's first child, and the path is that one's:
`expect:size` over `legacy:xml-children($.body.order)` is located at `$.body.order`. A reader is told
which element failed, and a host can point at it.

One node can find several things wrong with one value: a pact plugin's content matcher compares a whole
body and answers each difference it found, located in its own words. Its `error` may then carry
`mismatches`, a list of what it found, each a `message` and an optional `at`, where the node locates it
inside the value under test
([ADR 0110](../../decisions/0110-a-v1-v4-plugin-body-compiles-to-its-bridges-compare-contents-and-one-node-reports-each-mismatch-it-found.md)).
The node keeps its one `message`, which names them all, and its one absolute `path`. `at` is not a
path in this grammar's sense: it is in a document only the component decodes, and is passed on as
written. A run reports each entry as a mismatch of its own, at the node's path, with its `at`; the
executed form (§3.2) shows the node's own message.

A `container`'s result is the conjunction of its children's: `error` if any child errored, otherwise
`ok`. This is what makes a plan's root result the interaction's verdict, and what makes any subtree's
result a meaningful sub-verdict — which is what `explain --executed` shows.

An `error` is a value, not an exception. Execution does not stop at the first one: an interpreter MUST
execute every node whose inputs are available, so that one run reports every mismatch rather than the
first. This is the plan-level statement of the protocol's errors-are-values rule (protocol spec §10.1)
and it is what makes a failure report worth reading.

### 2.4 Execution

An interpreter walks the tree depth-first, left to right. Children are executed before the node that
owns them, except where an action is **lazy** — `flow:if` evaluates its condition before its branches,
`flow:or` stops at the first success — and every lazy action MUST declare it (§4.2), because a reader of an
executed plan needs to know whether an unannotated node was skipped or never reached.

A `flow:or` that succeeds needed only the alternative that did. The alternatives that failed before it
stay in the executed plan, with their `error` results, so a reader sees what was tried, but they are
**not mismatches**: the interaction's mismatches are the `error` results that decided its verdict, and
these did not. A `flow:or` that fails reports every alternative's (staged plan S2.18).

An absent value is **one mismatch**, however many nodes test it. When a node's value under test (its
first child's value, §4.2) is absent, every other `error` whose value under test is absent at that path
or under it is that one's, and not a mismatch of its own: a missing member is one mismatch, not one per
member its shape describes. The one kept is the shallowest, first in the walk where two share a path,
reported in the place of the first error it stands for, and its `folded` counts the others. Every node
still runs, and the executed plan keeps every `error`; only the list of mismatches is folded. An error
that a node located with `at` (§2.3) is never folded
([ADR 0134](../../decisions/0134-report-an-absent-value-once-whatever-its-shape-checks-under-it.md)).

Values reach the plan through **resolvers**. A `resolve` node holds a path — `$.query`,
`$.body.items`, `$.headers.content-type` — resolved against the interaction context by the transport
and content components that own those parts. The kernel does not know what a header is; it knows how
to ask. A path is segments: `.name` for a member, `[n]` for an element, and `['name']` for a member
whose name has a character the plain form would end at (`.`, `[`, `]`, `'`, `\`, `{`, `}`, `~` or white
space), with `\` and `'` escaped by a `\` (`$.body.order['@{urn:names}name']`,
[ADR 0039](../../decisions/0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md)).

A resolver can say a slot **could not be decoded**: its content component refused its octets
(component-interfaces spec §6.1). A shape never applies to a guess, so a node whose value under test is
read from that slot is **not executed**, and has no result. The innermost container holding every node
that reads the slot reports it instead, once: its result is an `error` at the slot's path carrying the
component's message, such as `could not be decoded as 'text/csv': …`. A node that reads something else
still runs beside it, and so does `match:content-type`, which reads a slot's octets and labels, not its
document. A container all of whose nodes were not executed, and which does not report the slot, has no
result either
([ADR 0101](../../decisions/0101-a-slot-that-cannot-be-decoded-fails-at-the-slot-a-decodes-losses-are-warnings-and-encode-is-given-the-shape.md)).

### 2.5 Determinism

**Compiling the same inputs with the same engine MUST produce the same plan**, node for node, in the
same order: no map iteration order, no hashing, no clock, no randomness. Ties in any ordering decision
are broken by declaration order in the source shape or matching rules.

This is the property golden corpora depend on (§6) — a compiler that emits structurally equivalent
plans in varying order makes every corpus case flaky, and a flaky corpus is worse than none.

It is deliberately *only* the within-a-version property. Across versions a plan may legitimately
differ, and §7 is where that is stated and bounded.

## 3. The text forms

### 3.1 The pretty form

Nodes are written with a sigil, children in parentheses, one per line, indented two spaces:

| Kind | Sigil | Example |
|---|---|---|
| `container` | `:` | `:query-test`, `:"query parameters"` (quoted when it contains whitespace) |
| `action` | `%` | `%expect:empty` |
| `value` | none | `'a string'`, `42`, `true`, `NULL`, `BYTES(15, PGZvbz50ZXN0PC9mb28+)` |
| `resolve` | `$` | `$.query` |
| `resolve-current` | `~>` | `~>.name` |
| `pipeline` | `->` | `->` |
| `splat` | `**` | `**` |
| `annotation` | `#{ }` | `#{'the shipped-order case'}` |

```text
(
  :query-test (
    :"query parameters" (
      %expect:empty (
        $.query,
        %value:join (
          'Expected no query parameters but got ',
          $.query
        )
      )
    )
  )
)
```

A bytes value is written `BYTES(<length>, <base64>)`: its length in octets, then its base64 (protocol
spec §2.5). The base64 is cut after 48 characters, which are the first 36 octets, and the cut is marked
`...`, which no base64 alphabet holds: `BYTES(2048, iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAA...)`.
The length is always whole, so a cut value still says how big it is. The same form is used wherever a
bytes value appears in a result or a mismatch message.

This is a **specified surface**, not a debugging convenience. It is what `explain` prints, what a
golden corpus records (§6), and what a user reads when a verification fails, so it is governed like a
schema: the sigils and layout above are fixed, and a renderer MUST produce exactly this form.

### 3.2 The executed form

The executed form is the same tree with ` => <result>` appended to every node that produced one.
Nothing else differs — one renderer, two modes, so a user comparing a plan with its execution is
comparing like with like.

```text
(
  :query-test (
    :"query parameters" (
      %expect:empty (
        $.query => {'a': 'b'},
        %value:join (
          'Expected no query parameters but got ' => 'Expected no query parameters but got ',
          $.query => {'a': 'b'}
        ) => 'Expected no query parameters but got {\'a\': \'b\'}'
      ) => ERROR(Expected no query parameters but got {'a': 'b'})
    ) => BOOL(false)
  ) => BOOL(false)
)
```

A resolved value that is not there — a member the reply does not have, an index past its end — is
written `ABSENT`, and a `null` is `NULL`. They are different facts, and `check:exists` tells them
apart, so the executed form does too. `ABSENT` is a result only: no `value` node can hold it, since no
document can.

A node with no ` => ` was **not executed**. That is a fact worth reading — it means a lazy branch was
skipped or an earlier failure left the value unavailable — and it is why §2.4 requires laziness to be
declared rather than incidental.

### 3.3 Styling on a terminal

A host printing either form to a terminal MAY style it, colouring each piece by what it is: a sigil,
a value, a result. Styling only wraps the text: with it removed, what remains MUST be exactly the
form above. The form is never styled where it is recorded or read by a program — the
`verification/explain` result, the `verification/executed-plan` event, a corpus snapshot, a file, a
pipe — and a host honours its platform's conventions for turning styling off and on (`NO_COLOR`,
`CLICOLOR_FORCE`). The engine never styles; it does not know where its text is going.

The engine does say what each piece is, to a host that asks: the `text-segments` beside a text form
(engine-protocol spec §2.7, [ADR 0054](../../decisions/0054-carry-an-errors-causes-as-a-chain-and-mark-display-text-with-segments.md)).
Each piece's `kind` is the token kind a reader of the form would give it: `label` for a container,
`action`, `path` for a `resolve` or `resolve-current`, `operator`, `annotation`, `string`,
`number`, `literal`, `arrow` for `=>`, `pass` for `BOOL(true)`, and `fail` for `BOOL(false)` and
`ERROR(...)`. Whitespace and punctuation are plain. A host styles a form from its segments, never by
parsing it.

## 4. The action set

### 4.1 Naming and namespacing

**An action name is `namespace:name`, with exactly one `:`.** Both halves are kebab-case. There are no
unnamespaced actions. The namespace says who defined the action, and that is the first thing a reader
of `explain` output needs to know about a node:

- **Six namespaces are reserved for this specification:** `flow`, `value`, `expect`, `check`, `match`
  and `legacy` (§4.2). An action in one of them is a core action, defined here, or it is nothing: an
  engine MUST NOT resolve a name in a reserved namespace to a component.
- **Every other namespace is a component's.** A component contributes actions under its own identifier:
  `protobuf:decode`, `http:status-class`, `csv:integer`. The requirement that pulls the component in
  travels in the interaction spec, not in the plan node.
- **A component MUST NOT declare a reserved namespace**, and an engine MUST refuse one that does, at
  load, naming it (component-interfaces spec §2). Without that, a component called `expect` could
  contribute `expect:unique`, indistinguishable from a core action and colliding with the grammar
  version that adds one.
- **An unknown action is a named failure**, never an ignored node (shape spec §3.7's rule, applied
  here): silently skipping a node drops a constraint while still reporting success.

The rules mirror the shape language's (shape spec §3.5), for the same reasons, with one difference:
the shape language reserves the *unnamespaced* names and a plan has none. A reserved set that is a
short list of namespaces can be checked when a component loads; a rule about the absence of a prefix
could not stop a component naming itself after a core family, which is the hole v0 had.

Further reserved namespaces are added only by a new major version of the grammar (§7.1). Within v1 the
set is these six, so a namespace outside it is a component's to take and stays that way.

### 4.2 Core actions

| Namespace | What it holds | Actions | Lazy |
|---|---|---|---|
| `flow` | control | `flow:and`, `flow:or`, `flow:if`, `flow:error`, `flow:apply`, `flow:for-each`, `flow:tee` | `flow:or`, `flow:if` |
| `value` | value transforms | `value:join`, `value:join-with`, `value:length`, `value:lower-case`, `value:upper-case`, `value:to-string` | |
| `expect` | structural assertions | `expect:object`, `expect:array`, `expect:empty`, `expect:not-empty`, `expect:count`, `expect:size`, `expect:entries`, `expect:absent` | |
| `check` | boolean checks | `check:exists`, `check:equals`, `check:null` | |
| `match` | one per value operator of the shape language (§4.3) | `match:*` | |
| `legacy` | v1–v4 semantics no shape compiles to (§4.4) | `legacy:only-entries`, `legacy:array-contains`, `legacy:for-each-by-index`, `legacy:min-type`, `legacy:max-type`, `legacy:min-max-type`, `legacy:header-value`, `legacy:header-text`, `legacy:body-type`, `legacy:message-type`, `legacy:xml-children`, `legacy:xml-only-children`, `legacy:parses-as`, `legacy:mime-part`, `legacy:json-text`, `legacy:json-octets`, `legacy:content-type` | |

**Every core action takes at least a fixed number of children**, and a node with fewer is malformed:

| Least children | Actions |
|---|---|
| 0 | `flow:and`, `flow:or`, `flow:apply`, `flow:tee`, `value:join` |
| 1 | `flow:error`; `value:join-with`, `value:length`, `value:lower-case`, `value:upper-case`, `value:to-string`; `check:exists`, `check:null`; `expect:object`, `expect:array`, `expect:empty`, `expect:not-empty`, `expect:absent`; `match:any`, `match:string`, `match:number`, `match:integer`, `match:decimal`, `match:boolean`, `match:null`, `match:datetime`, `match:date`, `match:time`, `match:semver`, `match:any-of`, `match:contains`; `legacy:only-entries`, `legacy:xml-children`, `legacy:xml-only-children`, `legacy:json-text`, `legacy:json-octets` |
| 2 | `flow:if`, `flow:for-each`; `check:equals`; `expect:count`, `expect:entries`; `match:equality`, `match:type`, `match:regex`, `match:include`, `match:content-type`; `legacy:array-contains`, `legacy:for-each-by-index`, `legacy:header-value`, `legacy:header-text`, `legacy:body-type`, `legacy:message-type`, `legacy:parses-as`, `legacy:content-type` |
| 3 | `expect:size`; `legacy:min-type`, `legacy:max-type`, `legacy:mime-part` |
| 4 | `legacy:min-max-type` |

The first child is the value under test wherever there is one. The engine's own compilers never emit a
short node, so this is a rule about documents somebody else wrote, such as a plan handed back to be
executed, and an interpreter that meets one MUST give
the node an `error` result naming the action and the count (§8). It MUST NOT fail in any other way —
the protocol's errors-are-values rule (protocol spec §10.1) holds for a malformed plan as it does for a
mismatch.

The `check:` family is what the `expect:` and `match:` families are not: a check **yields a boolean**,
an assertion **fails**. Both are needed and they are not each other's negation in any useful sense — a
presence *branch* asks a question and carries on either way, while a `forbidden` member makes a claim
that can be wrong. Every conditional in §5.2 takes a `check:` action as its condition, and no `match:`
or `expect:` action ever appears in one; an assertion in a condition position would fail the
interaction while deciding a branch, which is not a thing a reader could be expected to predict.

`expect:count` asserts an exact size and `expect:size` a range, with `NULL` for an unbounded end.

`expect:object` and `expect:array` assert the *kind* a structural operator admits (§5.2). They are
assertions rather than matches because that is what they are — a structural property of the value,
like its size — and they are not per-operator actions of the sort §4.3 rules out: `object` and
`each-entry` both emit `expect:object`, `array`, `each-like` and `contains` all emit `expect:array`,
and neither action tells a reader which operator produced it. Without them a structural operator's
plan asserts nothing about a value of the wrong kind, which §5.1's obligation does not allow: an
`object` all of whose members are `optional` would otherwise accept the number `7`, and an
`each-like` with `min: 0` would accept a string, because a string has a length and splats to
nothing.

### 4.3 The matching family

There is one `match:` action per **value** operator of the shape language (shape spec §4.1):

| Shape operator | Action |
|---|---|
| `any` | `match:any` |
| `equality` | `match:equality` |
| `type` | `match:type` |
| `string` `number` `integer` `decimal` `boolean` `null` | `match:string`, `match:number`, … |
| `not-empty` | `expect:not-empty` (a structural assertion, not a match) |
| `regex` | `match:regex` |
| `datetime` `date` `time` | `match:datetime`, `match:date`, `match:time` |
| `include` | `match:include` |
| `content-type` | `match:content-type` |
| `semver` | `match:semver` |
| `any-of` | `match:any-of` |
| `contains` | `match:contains` |

The **structural and dimensional** operators — `object`, `array`, `each-like`, `each-entry`,
`optional`, `forbidden`, `nullable`, `one-of` — have **no action of their own**. They compile to plan
*structure*: containers, control actions and assertions (§5).

That split is the design, not an accident of the table. An `optional` compiled to a `match:optional`
action would hide the presence decision inside an opaque node, and the whole claim of the plan model
is that a user can see what the engine will do. Compiled to structure, the presence check is a node
with a name, a result and a line in the output.

### 4.4 The legacy family

The v1–v4 compiler (design 3.5) emits from the same set. Most of it overlaps: `match:regex` serves
both compilers with one semantics, matching anywhere in the value (shape spec §4.2), and the v1–v4
compiler emits a pact's pattern anchored, `^(?:…)$`, because today's verifiers match it against the
whole value (staged plan S1.18). The pattern a plan prints is the one it matches. Where the two
compilers differ is small and worth naming:

The v1–v4 compiler compiles a body as a document in the protocol's model, not as JSON: a JSON body, a
text body's string, a binary body's bytes, or whatever a content component decoded (staged plan S1.20).
A v1–v4 JSON object's members are a set, so it compiles them by name. A form body is compiled as a query
string is, with the body's rules: each name's values in order, and every name required whichever part it
is in, as today's verifier compares a form
([ADR 0038](../../decisions/0038-read-form-bodies-as-a-query-string-through-a-built-in-form-component.md)).
An XML body is walked as today's verifier walks one, over the XML component's document (component-interfaces
spec §6.1): each element by the rule at its path or by its name, then its attributes, its text and its
children, grouped by name, with rules found by pact's own paths (`$.a.b['@c']`, `['#text']`, no index)
([ADR 0039](../../decisions/0039-read-xml-bodies-by-element-name-through-a-built-in-xml-component.md)).
An element's text is compared as its `#trimmed`, each text node trimmed, as today's verifier reads it,
though a pact's rules name it `['#text']`
([ADR 0075](../../decisions/0075-keep-xml-text-as-written-beside-the-text-todays-verifier-reads.md)).
A multipart body is compared as today's verifier compares one, over the multipart component's document
(component-interfaces spec §6.1): each of the pact's parts against the reply's first part of its name,
or its unnamed part at the same position among the unnamed ones; then the part's headers, and its body,
a field of text as text and anything else as a body of its own type, with the rules under `$.<part>`
moved to the part's root
([ADR 0040](../../decisions/0040-read-multipart-bodies-by-part-name-through-a-built-in-multipart-component.md)).
A type rule on a value that is text (a path, a header, a query or form value, an XML attribute or text)
reads the text, as today's verifier does: `legacy:parses-as`.

The actions only the v1–v4 compiler may emit are the `legacy` namespace, and nothing else is in it, so
"which compiler may emit this" (§4.5) is read off a node's name. One action goes the other way, and
one is the shape compiler's but for a single v1–v4 use:

| Action | Emitted by | Note |
|---|---|---|
| `legacy:only-entries` | legacy only | v1–v4's request bodies are closed by default; response bodies (like every shape) are must-ignore — design 3.5 verified this asymmetry against the 803 specification test cases rather than assuming a single default, and only the request side ever emits this action. No shape compiles to it either way — ADR 0007 commitment 4 refuses closed objects, and §5.3 makes that a checkable rule rather than a convention. |
| `legacy:array-contains` | legacy only | v4's `ArrayContains`, one variant (ADR 0042): its children are the array and a template, and it succeeds when the template succeeds for **some** element, run with that element current. Elements are not claimed, so one element may satisfy two variants, as today; the shape language's `contains` (`match:contains`) has each entry claim a distinct element instead. Optional third and fourth children, the variant's index and the pact's element, name the variant when none matched (`Variant at index 0 (…) was not found in the actual list`). The template's container is labelled with the array's path and `[?i]`, whichever element satisfies variant `i` (`$.items[?0].id`): `[i]` would name the reply's `i`th element and `[*]` every element, and this segment, being legacy-only, is not one of the shape language's (shape-language spec §6.2) |
| `legacy:for-each-by-index` | legacy only | a list with a rule whose elements the pact does not compare alike ([ADR 0135](../../decisions/0135-compare-a-ruled-lists-elements-by-index-and-upgrade-one-whose-elements-differ-by-position.md)): `flow:for-each` with a template for each index, labelled as that element (`$.items[0]`), and a last one, labelled `[*]`, for every element past them. A template whose index the list does not reach is not run. Where every position makes the same check the legacy compiler emits `flow:for-each` |
| `legacy:min-type`, `legacy:max-type`, `legacy:min-max-type` | legacy only | v1–v4's `MinType`/`MaxType`/`MinMaxType`: a type check plus a size bound, enforced only when the resolved value is an array — a string's characters and an object's members are not items — and never emitted bounded for a cascaded rule, which the legacy compiler reduces to `match:type` (design 3.5's write-up of exactly why). The shape language has no single operator combining the two — `type` and `each-like`'s cardinality are separate operators there. |
| `legacy:header-value` | legacy only | v1–v4's default (no matching rule) comparison of the two headers they read as media types, `Accept` and `Content-Type` (`pact_models::headers::PARAMETERISED_HEADERS`) — not plain string equality: each comma-separated element is compared with the one at its index, and there must be as many; a MIME-shaped element compares type and parameters as a set (order- and case-insensitive on the parameter values, extra actual parameters allowed), anything else is exact and case-sensitive. A header with several values is compared as their join with `", "`. A header with a rule has no `legacy:header-value`: the rule applies to each of its values, under a `flow:for-each`, as today's verifier applies it ([ADR 0082](../../decisions/0082-compare-a-list-valued-header-as-its-elements-when-the-contract-says-it-is-a-list.md)). Shapes match a header's value with the ordinary value operators (§4.3) instead, and a `Content-Type`, or an `Accept` of one media type, with the HTTP component's `http:media-type`, which `janus upgrade` writes for one with no rule ([ADR 0071](../../decisions/0071-compare-a-content-type-as-a-media-type-with-the-http-components-http-media-type.md), [ADR 0083](../../decisions/0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md)), and a header v1–v4 compare as a list with its `http:list` (ADR 0082). |
| `legacy:header-text` | legacy only | v1–v4's default (no matching rule) comparison of every other header: its text, exact and case-sensitive, ignoring whitespace around a comma, a parameter compared as any other text ([ADR 0083](../../decisions/0083-compare-accept-and-content-type-as-media-types-and-every-other-headers-parameters-as-text.md)). A header with several values is compared as their join with `", "`. Shapes compare such a header with `equality`, or `http:list` where v1–v4 compare it as a list (ADR 0082). |
| `legacy:body-type` | legacy only | v1–v4's check that a body is of the pact's content type before it is compared (ADR 0036): its children are the received `Content-Type`, the pact's type and, for a whole body, the type the received octets were detected as (`$.response.detected-type`), which a verifier captures only when the body has content and no label that is a type, and which is then the one compared ([ADR 0137](../../decisions/0137-hold-an-unlabelled-reply-to-its-detected-type-and-a-ruled-body-to-having-content.md)). With neither, the check passes. So does an unknown type on either side (`*/*`), the same type and subtype, a `+suffix` aside, `application/xml` for `text/xml` and the reverse, or a suffix type whose suffix is the pact's subtype (`application/hal+json` for `application/json`); when the pact's type has parameters, the received one must have the same, and the same suffix. The legacy compiler emits it only when the pact names no `Content-Type` header, since `legacy:header-value` checks one it names; today's verifier checks a named one a second time before the body, and Janus deliberately does not ([ADR 0043](../../decisions/0043-check-a-pacts-content-type-once-on-the-header.md)). A shape's body type is its slot's declared content type (contract-file spec §5.5) instead, and `janus upgrade` writes this check as a pattern on the reply's `content-type` header ([ADR 0047](../../decisions/0047-upgrade-a-body-into-its-components-document-and-check-its-type-on-the-header.md)). |
| `legacy:message-type` | legacy only | v1–v4's check that a produced message's contents are of the pact's content type before they are compared (staged plan S1.7, [ADR 0046](../../decisions/0046-ask-a-provider-for-a-message-through-produce-message-and-let-the-transport-name-its-parts.md)): its children are the produced message's content type and the pact's. Stricter than `legacy:body-type`, as today's verifier is for a message (`ContentType::is_equivalent_to`): two XML types agree when the pact's has no parameters or the same ones; otherwise the type and subtype must be the same, a `+suffix` aside, and when the pact's type has parameters the suffix and parameters must be too. A message with no content type has the unknown one, `*/*`, which agrees with nothing else. When a v4 asynchronous message's contents name a type its metadata does not, the legacy compiler also expects it as the metadata's `contentType`, with `legacy:header-value` or the pact's rule, under a `flow:if` on `$.message.stated-type`: the `contentType` the produced message's own metadata has, which a verifier captures only when there is one ([ADR 0138](../../decisions/0138-hold-a-message-to-its-contents-type-as-metadata-when-it-states-one.md)). Fails with today's `Expected message with content type <pact's> but was <produced>` |
| `legacy:xml-children` | legacy only | an XML element's child elements, as their names, one per child (ADR 0039): what a size rule or `notEmpty` on an element counts. Absent for an absent element |
| `legacy:xml-only-children` | legacy only | an XML element has no child element but those its children name (ADR 0039), failing with today's `Unexpected child <name/>`. A response's element is held to it where a type rule reaches its children; a request's is closed by `legacy:only-entries` |
| `legacy:parses-as` | legacy only | a string read as today's verifier reads one against a type rule (ADR 0039): its second child is `number` or `decimal` (parses as a floating-point number), `integer` (as an unsigned one) or `boolean` (`true` or `false`). Shapes compare a value's kind with `match:number` and the rest instead |
| `legacy:mime-part` | legacy only | a multipart part is there and of the pact's kind (ADR 0040): its children are the part, `field` or `file`, and the part's name. A field has a `Content-Disposition` header and no `filename`; any other part is a file. Fails with today's `Expected a MIME part '<name>' but was missing` or `Expected a MIME field '<name>' but was file` (or the reverse) |
| `legacy:json-text` | legacy only | what v1–v4's rules about text (`regex`, `include`, `date`, `time`, `timestamp`) compare of a JSON value: text as it is, and any other value as today's verifier writes it, compact JSON with an object's members by name ([ADR 0144](../../decisions/0144-apply-a-v1-v4-rule-about-text-to-a-json-values-text.md)). An absent value stays absent. Shapes apply their operators to the value itself |
| `legacy:json-octets` | legacy only | the octets a v1–v4 `contentType` rule reads of a JSON value: those a string is the base64 of, or else its text, and any other value's `legacy:json-text` ([ADR 0145](../../decisions/0145-detect-a-v1-v4-content-type-from-the-octets-alone.md)) |
| `legacy:content-type` | legacy only | a v1–v4 `contentType` rule: what the octets are detected as, by their first bytes and then as text, whatever they are labelled ([ADR 0145](../../decisions/0145-detect-a-v1-v4-content-type-from-the-octets-alone.md)). `match:content-type`, a shape's, reads the label and asks the content components |
| `match:any-of` | shapes only | v1–v4 has no enumeration |
| `expect:absent` | shapes; v1–v4 for an empty body only | v1–v4 asserts one absence: a body the pact declares empty or null fails when the actual one has content, as today's verifier fails it ("Expected empty body but received …") and passes it when the actual one is missing or empty. The v1–v4 compiler emits `expect:absent` on the body slot for that, and nowhere else |

This is why the forked action set is worth keeping rather than replacing: it is the legacy half of the
answer, already validated against pact-reference's 803 specification test cases. What this grammar adds
is the shape half.

**Both paths must agree.** A v1–v4 pact can reach a plan two ways: compiled directly (design 3.5), or
upgraded to shapes (design 2.5) and compiled as shapes. Where both paths exist for the same input they
MUST produce the same verdicts over the same values. They need not produce the same plan — and §6
requires corpus cases that check exactly this, because two compilers agreeing is a claim, and an
unchecked claim about migration is how migrations break.

### 4.5 Which compiler may emit what

An action carries a set of compilers permitted to emit it, and the name says which: the shape compiler
MUST NOT emit an action in the `legacy` namespace, and the v1–v4 compiler MUST NOT emit `match:any-of`,
nor `expect:absent` anywhere but on the body slot of a body the pact declares empty or null (§4.4). An
engine MUST reject a plan in which the shape compiler emitted a `legacy:` action,
as an internal error — this is the mechanism that keeps 2.2's must-ignore guarantee true rather than
merely intended. A guarantee that depends on nobody writing the wrong line is not a guarantee.

### 4.6 Component actions

Everything content- or transport-specific is in a component's namespace and contributed: a component
operator's action (`http:status-class`, `http:list`), and an action a content component substitutes
for a value operator under its type (`csv:integer`, §5.4). None of them is core, and the kernel
resolves none of them itself. Decoding is not an action: the component that handles a slot's declared
type decodes it before the plan runs, and the plan resolves the document
([ADR 0100](../../decisions/0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md)
decision 6).

This is the largest single change from the forked engine (§9), and it is not a stylistic preference:
it is the architecture rule that the kernel knows nothing about HTTP or JSON, applied to the one place
where the knowledge would otherwise be invisible — inside the interpreter's dispatch table rather than
in an obviously content-shaped module. Whether the JSON component ships in-tree is design 2.6's
question and does not change this: in-tree components implement exactly the same interface.

### 4.7 Reading grammar v0

Grammar v0 named actions three ways: a component's carried its namespace, most core ones carried a
*family* prefix that was a convention and not a scope, and control and value actions carried nothing.
v1 renames, and does nothing else. **An engine that reads v1 SHOULD also read a v0 document, by this
mapping**, one name to one name:

| v0 | v1 |
|---|---|
| `and`, `or`, `if`, `error`, `apply`, `for-each`, `tee` | `flow:and`, `flow:or`, `flow:if`, `flow:error`, `flow:apply`, `flow:for-each`, `flow:tee` |
| `join`, `join-with`, `length`, `lower-case`, `upper-case`, `to-string` | `value:join`, `value:join-with`, `value:length`, `value:lower-case`, `value:upper-case`, `value:to-string` |
| `expect:only-entries` | `legacy:only-entries` |
| `match:array-contains` | `legacy:array-contains` |
| `match:min-type`, `match:max-type`, `match:min-max-type` | `legacy:min-type`, `legacy:max-type`, `legacy:min-max-type` |
| `match:header-value` | `legacy:header-value` |
| — | `legacy:for-each-by-index`, `legacy:body-type`, `legacy:message-type`, `legacy:xml-children`, `legacy:xml-only-children`, `legacy:parses-as`, `legacy:mime-part`, `legacy:json-text`, `legacy:json-octets` and `legacy:content-type`, which v0 did not have |
| every other `expect:*`, `check:*` and `match:*` action | the same name |
| `<component>:<name>` | the same name |

A document is read under the grammar it declares and no other (§7.1): a v0 plan that says
`flow:if` is naming a component called `flow`, and a v1 plan that says `if` is naming nothing. What
an engine *shows* is always v1 — a v0 plan's nodes are printed by `explain` under their v1 names, so
a plan has one vocabulary whoever wrote it. v0 also reserved a `convert` family that never had an
action; v1 does not reserve it.

This is what [ADR 0022](../../decisions/0022-a-fragment-replaces-its-slots-plan-and-declares-a-grammar-the-engine-says-it-reads.md)
designed for, an older document read by a newer engine by rule. It was written for components' plan
fragments, which ADR 0100 withdrew; it still governs every plan document an engine reads.

## 5. Compiling shapes to plans

### 5.1 The obligation

Shape spec §7.4 states the rule and this specification inherits it unchanged: **the plan compiled for
a shape `S` MUST accept exactly `admits(S)`**. Nothing here constrains which actions a compiler uses
to achieve it; §6 is where the correspondence stops being a claim.

Under a variant assignment the shape is narrower (shape spec §7.1, variant spec §5.2), and so is the
plan: a compiler given an assignment pins each dimensional operator to its selected point and compiles
the narrowed shape. A plan is therefore compiled *per variant*, and two variants of one interaction
are two plans.

### 5.2 Operator by operator

| Operator | Compiles to |
|---|---|
| value operators | the matching action of §4.3, applied to the resolved value |
| `object` | `expect:object`, then a `container` per named member, in order of name, each holding the member's compiled shape; no assertion about unnamed members |
| `array` | `expect:array`, `expect:count`, then a `container` per index |
| `each-like` | `expect:array`, `expect:size` for the cardinality, plus `flow:for-each` over a `splat` of the elements, with the item shape compiled once and applied to `resolve-current` |
| `each-entry` | `expect:object`, then the same over entries, with `entry` values (§2.2) feeding key and value shapes |
| `optional` | `flow:if` on `check:exists`: present branch compiles `of`, absent branch is `ok` |
| `forbidden` | `expect:absent` |
| `nullable` | `flow:if` on `check:null`: null branch is `ok`, otherwise compile `of` |
| `one-of` | nested `flow:if` on `check:equals` of the discriminator, one branch per alternative, `flow:error` on no match naming the value read |
| `any-of` | `match:any-of` with the options as `value` children |
| `contains` | `expect:array`, then `match:contains` — opaque, per shape spec §4.1 |
| a component operator | the action of the same name, with two children: the resolved value and the operator's members as an object `value` (shape spec §3.5). Pinned to points its component contributes, the members are narrowed by each point's own (component-interfaces spec §7.4) |

Every structural operator leads with the kind it admits (shape spec §4.3: "`object` admits objects",
"`each-like` admits arrays whose length is in `[min, max]`"). Emitting it is not belt-and-braces: the
operators below it address *members* and *elements*, and a value of the wrong kind has neither, so
without the assertion they have nothing to fail on. §5.1's obligation is the reason, and corpus case
`shapes/structural-kind-guard` is where it stops being a claim.

The must-ignore default (shape spec §4.3) is visible here as an *absence*: `object` compiles no
assertion about members nobody named. Extra fields are admitted because nothing in the plan looks at
them, which is the most inspectable form the guarantee could take. The kind assertion does not touch
that — it says what the value *is*, never what members it may carry.

### 5.3 What the shape compiler may not emit

The shape compiler MUST NOT emit `legacy:only-entries` or any other action that fails on an unnamed
member, and no action in the `legacy` namespace at all. §4.5 makes this checkable; ADR 0007 commitment 4
is why it is a rule.

Nor may a shape *ask* for a core action by name. A component operator compiles to the action of the
same name (shape spec §3.5), so an operator spelled in a reserved namespace would be a core action
reached from outside the compiler's own table, with whatever arguments the shape happened to carry.
The shape language refuses such an operator before anything is compiled (shape spec §3.7), which is
what makes "the shape compiler emits a core action only where §5.2 says so" true of every shape and not
only of well-meant ones. Corpus case `shapes/reserved-namespace-operator` is the evidence.

### 5.4 A content component's substitutions

A content component may say which of its actions stands for a value operator under its content type
(component-interfaces spec §6.3,
[ADR 0100](../../decisions/0100-a-content-component-says-what-a-value-operator-means-for-its-type-and-the-engine-compiles-every-slot.md)):
CSV has no types, so its `integer` is text that spells one, `csv:integer`. In a slot that component
decodes, the shape compiler emits the component's action wherever §5.2 gives a substituted operator's
action, with the same children, and compiles everything else as §5.2 says, including every variant's
narrowing (§5.1; shape spec §7.1). A narrowed form takes the substitution of the operator
whose action it is: an `any-of` pinned to one literal is `equality`'s `match:equality`, and a
`nullable` pinned to null is `null`'s `match:null`. Only value operators are substituted. The slot's
container begins with an `annotation` naming the content type, the component and each operator's
action, so the plan says why a component's action is where a core one would be:

```text
:body (
  #{'decoded as text/csv by csv: integer is csv:integer'},
  %expect:array ( $.response.body ),
  %expect:count ( $.response.body, 3 ),
  %flow:for-each (
    ** ( $.response.body ),
    :"$[*]" (
      %expect:object ( ~> ),
      :"$[*].items" ( %csv:integer ( ~>.items ) )
    )
  )
)
```

§5.1's obligation stays the compiler's. The component says what one value operator means for its type
and never sees structure, so it cannot widen what a variant demonstrated.

## 6. Golden corpora

### 6.1 A case

Schema: [`schemas/v1/corpus-case.schema.json`](schemas/v1/corpus-case.schema.json). A case is a
directory holding four files:

| File | Holds | On a diff |
|---|---|---|
| `case.json` | the input, the captured values, and the expected verdict with every expected mismatch, a folded one with its `folded` count (§2.4) | its `result` is an **assertion** — a diff is a bug |
| `plan.txt` | the compiled plan, pretty form (§3.1) | **snapshot** — regenerate and review |
| `executed.txt` | the executed plan, executed form (§3.2) | **snapshot** — regenerate and review |
| `README.md` | what the case is evidence for, when the one-line `description` is not enough | — |

The split is deliberate: the two halves that are text snapshots are *files a human diffs*, not strings
inside a JSON document where every newline is an escape. A corpus nobody can read in a pull request is
a corpus nobody reviews.

`values` are JSON, and the document model also has bytes (engine-protocol spec §2.4). A value that is
octets is written as its base64 and tagged in `encoded`, which maps a path in `values` to its
representation: `base64`, as engine-protocol spec §2.5 defines it. A binary body is the case that needs
it, since a body no content component claims is its octets (ADR 0036).

A slot whose octets could not be decoded has no value. `undecodable` maps its path to the message the
interpreter reports at it (§2.4), and `values` has no entry for it (ADR 0101).

**A case may say that its input is refused.** Some rules are about what never becomes a plan — an
operator nobody can contribute, a shape that does not parse. Such a case has `status: invalid` and a
`problems` list in place of `mismatches`: each problem has the `pointer` the engine reports (an RFC 6901
pointer into the input) and words its message must contain. The engine must refuse the input with
exactly those problems, in order. There is no plan, so the case has no `plan.txt` or `executed.txt`,
and its `values`, `encoded` and `undecodable` are empty.

### 6.2 Snapshots and assertions are different failures

Both halves fail a corpus run, and a reader must be able to tell which kind of red they are looking
at, because the remedies are opposite:

- **A `result` diff is a behaviour change.** The engine now accepts or rejects something it did not.
  Either the change is a bug, or it is a deliberate change to matching behaviour — in which case
  `corpora/` changes in the same commit, which is the rule `AGENTS.md` already states.
- **A `plan.txt` diff with `result` unchanged is a plan change.** A newer compiler may legitimately
  emit a different plan — a better optimisation, a clearer structure — and §7 permits it. The remedy
  is to regenerate the snapshot and let the diff land in the pull request.

The second is not a weaker check. The plan text is what a user sees when they run `explain`, so a
restructured plan is a user-visible change even when every verdict is identical, and a corpus that
recorded only verdicts would let it through silently.

### 6.3 What the corpus can and cannot prove

The results over captured values are **evidence** that a plan change was safe, not proof. Proving two
plans equivalent — that they accept the same set of values — is the subsumption problem again over a
richer language than shapes, and it is out of reach (shape spec §8 declares the same limit for
shapes). A corpus case says "these plans agree on these values". Choosing values that make that
worth something is the corpus author's job, and task 3.7 is where the coverage obligation lands: every
shape operator, representative v1–v4 constructs, and both compilation paths for the same input (§4.4).

## 7. Versioning and stability

### 7.1 Plans are renderings; the grammar is the record

The question the RFC leaves open is what stability a plan owes. The answer follows from asking what
records one:

| Where a plan appears | Lifetime | Read by another engine version? |
|---|---|---|
| `verification/explain` result | request/response | no |
| `verification/executed-plan` event | event stream | no |
| CI logs and failure artifacts | archived | in text, by a human |
| AI diagnosis traces (design 2.10) | within a run | no |
| golden corpora | checked into this repo | no — regenerated with the engine |

None of these crosses a version boundary. A component's plan fragment did, an *authored* plan-shaped
document shipped separately from the engine, until ADR 0100 withdrew fragments: a component now says
what a value operator means for its type, and the engine compiles every plan (§5.4). **No pact file
contains a plan**, and none ever should: it would freeze a
compiler's output into a contract, so improving the compiler would break pacts nobody can re-run, and
it would put a second source of truth beside the shape that the verifier actually matches against
(shape spec §7.3).

So:

- **The grammar is a versioned compatibility surface**, evolving additively under the protocol's rules
  (protocol spec §11.2) and enforced by the same CI checker. A version is `v<major>` or
  `v<major>.<minor>` (`v1` is `v1.0`); an additive change is a new minor, anything else a new major, and
  a reader reads its own major at any minor no newer than its own (component-interfaces spec §12.3, ADR
  0022). Node kinds, the value model, action naming and result kinds are what a reader of a plan
  document relies on. A reader MAY read another major where a rule says how, and never by guessing:
  v1's rule for v0 is §4.7.
- **An action's semantics are frozen once published.** A component whose action stands for a value
  operator (§5.4) is written against what that operator's core action does, and a plan a user read
  yesterday must mean the same today. New behaviour is a new action name — ADR 0007's commitment, for the same
  reason.
- **The plan produced for a given input is not stable across engine versions, and nothing may depend
  on it being so.** A newer engine may compile a better plan for the same shape. Corpora record plans
  knowing they get regenerated (§6.2); nothing else records them at all.

### 7.2 The contrast with variant sampling

Design 2.3 made variant selection deterministic *and* froze it under a name (`janus-ipog-v1`), because
the selected sample is recorded in a pact file. Plan compilation gets the first half and not the
second. The discriminator is exactly whether the artifact outlives the engine that produced it, and
stating it that way is what makes the two policies consistent rather than arbitrary.

## 8. Errors

Codes are the Engine Protocol's (protocol spec §10.2). This specification constrains three:

| Code | Category | When |
|---|---|---|
| `interaction-invalid` | `document` | a shape that cannot be compiled — including one whose operator is in a reserved namespace (§5.3) — with `problems[].path` at the node |
| `component-unavailable` / `component-failed` | `component` | a component's action whose component is missing, or which the component rejected (shape spec §3.7's table, applied to actions) |
| `internal` | `internal` | an action in a reserved namespace that the engine does not implement, or a compiler emitting an action §4.5 forbids it — both are engine bugs, not user errors |

A node with fewer children than its action takes (§4.2) is none of these codes when an interpreter
meets it: it is an `error` result on that node, like a mismatch, and the run carries on. The engine's
own compilers never emit one, so it reaches an interpreter only in a plan document someone else wrote.

A mismatch is **not** an error in this sense. It is an `error` *result* on a node (§2.3), carried in
the executed plan and reported through the plan's result form — which is what design 2.1 means by
`mismatches` being "documents in the plan grammar's result form".

## 9. What this takes from the v2 engine

ADR 0004 forked `pact_matching/src/engine` and said the kernel "inherits code written for matching
rules and carries that shape until 2.2/2.4 restructure it". This is that restructuring, stated at the
granularity of what survives.

**Kept, substantially unchanged:**

- The **node kinds** and the tree model. `container`, `action`, `value`, `resolve`,
  `resolve-current`, `pipeline`, `splat`, `annotation` are a generic expression tree with nothing
  matching-rule-specific in them.
- The **result model** — `ok` / `value` / `error`, with conjunction at containers.
- The **text forms and their sigils** (§3), which are already tested and already what `explain`
  prints.
- The **generic action families**: control, value, structural assertions, checks — 17 of the forked
  engine's 32 dispatched actions.
- The **legacy matching family**, which is the half already validated against 803 specification test
  cases (§4.4).

**Changed:**

- The **value model** collapses from fourteen kinds to eight (§2.2). `json`, `xml`, multi-string maps
  and string lists go; a decoded body is a document and a header set is an object.
- **Fourteen content- and transport-specific actions** become namespaced component contributions
  (§4.6): `json:*`, `xml:*`, `header:*`, `form:parse`, `multipart:parse`.
- The **matching family gains a shape half** (§4.3), derived from the operator set rather than from
  v1–v4 matcher names, and `legacy:only-entries` becomes legacy-only and unreachable from shapes
  (§4.5).

**Dropped:**

- `EMPTY` as a node kind — a Rust `Default`, not a grammar concept (§2.1).
- `NAMESPACED` as a value kind — the forked interpreter carries it with a `todo!()` at the point where
  it would be resolved. An unfinished concept is not an inheritance.

None of this trips ADR 0004's tripwire, which fires if "compiling shapes to the forked node grammar
proves fundamentally awkward — grammar changes so deep the fork stops paying for itself". The grammar
spine and the interpreter both survive; what changes is a value type that predates ADR 0006's document
model and an action set that was always going to need a second half. What *would* trip it is
discovering in task 3.3 that the spine cannot carry shape compilation at all.
