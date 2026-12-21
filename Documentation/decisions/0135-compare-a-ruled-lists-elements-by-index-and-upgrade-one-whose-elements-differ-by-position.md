# 0135 — Compare a ruled list's elements by index, and upgrade one whose elements differ by position

- **Status**: accepted
- **Date**: 2026-12-21
- **Plan tasks**: S1.41 (the legacy compiler and `janus upgrade`); found by S1.40
- **Evidence**: pact-reference's `pact_matching` 2.2.0, which `pact_verifier_cli` 1.5.0 builds:
  `matchingrules::compare_lists_with_matchingrule`, `match_list_contents` and the `DoMatch<&[T]>`
  implementation; S1.1's `matching-rules/list-elements-alike` and `list-elements-mixed` fixtures, on which
  244 of 992 verdicts disagreed before the change

## Context

The legacy compiler compiled a list with a matching rule as one template, from the pact's first element,
run over every element of the reply. That is what a list written as one example means, and it is what
pact-js, pact-jvm and `pact_ffi` mostly write. Today's verifier does something wider:

- it compares the reply's element at each index with the **pact's element at that index**, under the rules
  for that index, and only an element past the pact's last with the pact's first. An element the pact has
  and the reply lacks is not a mismatch, since the rule on the list covers its position;
- when the pact's list is empty it checks **nothing**, whatever the rule: not a size, nor an equality;
- of the rules themselves, only `type`, the size rules, `equality` and `notEmpty` ask anything of the list.
  A `regex`, `include`, `number`, `date` or similar rule on a list is about the elements it cascades to.

So `janus verify` failed replies today's verifier passes: `["red", "blue"]` under `equality` answered with
the same list, `["red", 1]` under `type` answered `["blue", 2]`, `[]` with `min: 2` answered `["blue"]`, and
any reply at all where a `regex` rule is on the list. `janus upgrade` had the same reading, and there the
shape language matters: `each-like` has one shape for every element, `array` has a shape for each but one
length, and there is no operator for "these, then any number like the first".

## Decision

1. **The legacy compiler compares a ruled list as today does.** Each position's template is compiled from
   the pact's element there, or its first, under the rules for that index. Where they all make the same
   check, a type rule reading only its example's kind, the plan is what it was: one template under
   `flow:for-each`. Where they differ it is a new action, **`legacy:for-each-by-index`**: the array, a
   template for each index, and a last one for every element past them.
2. **An empty pact list is checked only to be a list**, and a rule that asks nothing of a list compiles to
   nothing on it. In both, `expect:array` says that it is one.
3. **`janus upgrade` asks the compiler whether the elements are alike**, so the two cannot disagree on it.
   Alike, the list is an `each-like`, as before.
4. **A list whose elements are not alike upgrades to an `array`**, an entry for each position, at the pact's
   own length, or the nearest the size rules allow, an entry past the pact's last being its first element
   again. v1–v4 admit other lengths, so it is reported as a `rule-narrowed` judgement, unless the size
   rules admit only that length.
5. **An `equality` rule on a list upgrades to `equality` on the whole list**, with whatever is declared
   beside it: the pact's own list already meets the other rules, or no reply passes, which is reported. An
   empty pact list upgrades to an `each-like` of `any` with `min: 0`.

## Alternatives considered

- **`each-like` of the first element for a mixed list, reported.** What the upgrade did, unreported. The
  contract refuses the pact's own example: `["red", 1]` fails at its second element.
- **`each-like` of `any`, or of what the elements have in common.** It admits every length and passes
  replies the pact fails, `[2, "blue"]` for `["red", 1]`. The upgrade prefers a false failure to a false
  pass, as for `eachKey`, `arrayContains` and a rule for one key's value (ADR 0107).
- **`each-like` of a `one-of` over the elements.** A `one-of` needs a discriminator, which a v1–v4 pact does
  not name, and it would admit any element at any position.
- **A new shape operator, a prefix and then a rest.** It would say exactly this. Nobody has asked to write
  such a list: a mixed list under a type rule is nearly always an example that was not meant to be
  positional, and the shape language's operators are a promise every checker and SDK keeps.
- **Existing actions, `flow:if` on `check:exists` for each index.** They reach the pact's own positions, but
  nothing iterates over the elements past them.

## Consequences

- A v1–v4 pact with a rule on a list gets today's verdict: both fixtures agree on every verdict, with the
  mutations of their replies. A provider that failed under `janus verify` and passed under today's verifier
  for this reason now passes; and one can now fail, where a later element of the pact's list asks for
  something its first does not.
- An upgraded contract with a mixed list fails a reply of another length that the pact passes. The verdicts
  are in `corpora/verifier/upgrade-disagreements.json`, each a false failure, and `janus check` finds a
  provider whose list has no fixed length wider than such a contract. The remedy, which the finding
  states, is one example element in the pact.
- **Tripwire**: pacts from the pilots whose mixed lists are really of any length, where one example element
  cannot say what the consumer reads. That is the case for the prefix-and-rest operator.
