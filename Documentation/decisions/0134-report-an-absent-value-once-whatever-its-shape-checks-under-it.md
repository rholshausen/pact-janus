# 0134 — Report an absent value once, whatever its shape checks under it

- **Status**: accepted
- **Date**: 2026-12-18
- **Plan tasks**: S6.12
- **Evidence**: [the Drift team's feedback](../feedback/drift-pact-8291.md), item 12;
  `corpora/shapes/absent-subtree-folds/`; `corpora/legacy/v3-xml-body-mismatch/`, whose
  `item[1].#trimmed` now folds into `item[1]`; `engine/kernel/tests/multipart_messages.rs`'s
  `a_missing_part_is_one_mismatch_and_one_line_of_the_report`; plan-grammar spec §2.3 and §2.4,
  staged plan S2.18

## Context

A Janus contract written outside this repository, Drift's bundle message, describes each multipart part
down to its members. With one part left out, the report had about 25 lines, one for every node of the
part's shape, each saying in its own words that a value was absent:

```
$.message.body.coverage: Expected an array but got <absent>
$.message.body.coverage: Expected a countable value but got <absent>
$.message.body.coverage[0]: Expected an object but got <absent>
$.message.body.coverage[0].body: Expected an object but got <absent>
$.message.body.coverage[0].body.a: Expected a number but got <absent>
…
```

The plan is right to run every node: plan-grammar spec §2.3 requires an interpreter to execute every
node whose inputs are available, so that one run reports every mismatch, and `explain --executed` shows
each node's result. But an interaction's mismatches are not every `error` in its executed plan. S2.18
already decided that a `flow:or` that passed reports none of its failed alternatives, because they did
not decide the verdict. The checks under an absent value are in the same position: given the first, the
rest are certain, and say nothing a reader does not already know.

## Decision

1. **An absent value is one mismatch.** When an `error`'s value under test (its node's first child's
   value) is absent, every other such `error` at its path or under it, segment by segment, is folded
   into it. The one kept is the shallowest, and the first in the walk where two share a path. It is
   reported in the place of the first error it stands for, so mismatches keep the plan's order.
2. **It counts what it stands for.** A folded mismatch carries `folded`, the number of errors folded
   into it, on the protocol's `Mismatch` and in the corpus format. The report prints it after the
   message: `(4 more checks under it failed for the same reason)`. A mismatch that stands for none has
   no `folded`.
3. **Only the list of mismatches changes.** Every node still runs, and the executed plan keeps every
   `error`; the verdict is unchanged, since the folded mismatch is still one. The fold is in the kernel's
   `outcome`, so a verifier, a mock's mismatch reply, `explain`, a published result and the corpus all
   see the same list.
4. **What a component located is never folded.** An error a node reports with `at` (ADR 0110) is in a
   document only its component decodes, so its place cannot be compared with a path.
5. **It applies to v1–v4 pacts too.** The legacy compiler's plans fold by the same rule, and no verdict
   moves.

## Alternatives considered

- **Stop running a subtree once its root is absent.** It would make the executed plan shorter, but
  break §2.3's rule that every node whose inputs are available runs, and change every corpus snapshot
  with an absent subtree, for no difference in what a reader is told.
- **Fold in the report only.** The report would be one line, but every SDK's result, a mock's mismatch
  reply and the broker's published verification would still list each one. The list of mismatches is
  the engine's, so the fold is too.
- **List the folded paths.** Drift asked for "the members left out". The paths are those the contract's
  shape gives under the mismatch's path, which `janus explain` already shows, so a count says enough
  without growing every result.
- **Fold by message text.** The messages differ by action ("Expected an array", "Expected a countable
  value"), and the engine never reads its own text. The value under test being absent is structural.

## Consequences

- A missing part, member or element is one line of a report. A provider whose answer lacks several
  unrelated values still gets one mismatch for each.
- A mismatch that used to be reported below a folded one may now be reported in its place, and a
  consumer that counted mismatches sees fewer. The protocol's `folded` is an additive member.
- **Tripwire**: a reader who needs to know which checks a folded mismatch stands for, and finds
  `explain --executed` not enough, means `folded` should become the list the third alternative rejected.
