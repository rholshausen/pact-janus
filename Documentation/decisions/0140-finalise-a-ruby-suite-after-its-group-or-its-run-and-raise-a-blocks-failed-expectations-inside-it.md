# 0140 — Finalise a Ruby suite after its group or its run, and raise a block's failed expectations inside it

- **Status**: accepted
- **Date**: 2026-12-22
- **Plan tasks**: S6.1b4 (the Ruby SDK's test-framework integration)
- **Evidence**: [ADR 0064](0064-report-each-variants-test-verdict-to-the-engine-and-answer-with-its-result.md);
  [ADR 0065](0065-let-the-engines-host-write-and-merge-contract-files-in-identity-order.md);
  [ADR 0078](0078-run-a-test-framework-integrations-conformance-cases-in-a-project-of-their-own.md);
  [ADR 0139](0139-incubate-a-ruby-sdk-that-spawns-the-engine-with-bindings-the-pipeline-renders-as-views-over-a-hash.md);
  `conformance/cases/framework/*_spec.rb` and `*_test.rb`; `sdks/ruby/spec/frameworks_spec.rb`; a trial with
  ActiveSupport 8.1's parallel tests

## Context

An integration must run `finalise` after a suite's last `execute`, passing or not, and a withheld contract must
fail the suite (behavioural spec 'finalise'). RSpec has a hook for that, `after(:context)`. Minitest has none
for a class: its tests run in random order, across classes when they are parallel, and all it offers is
`Minitest.after_run`, once the run is over and its exit status decided.

Three things in the two frameworks also stop a failure from reaching the engine, or a contract from being
written:

- RSpec's `aggregate_failures`, which a suite may turn on for every example, holds a failed expectation until
  the example ends. `execute` has by then reported the variant as passed, so the engine writes a contract that
  a failed test recorded.
- Rails' parallel tests fork. `after_run` does not run in a fork, and nobody looks at how a worker exits.
- Minitest's runner calls `time` on each test, and `PactJanus::Shapes` has a `time` shape. A class that includes
  the shapes broke every Minitest run.

## Decision

1. **`pact_janus/rspec` and `pact_janus/minitest` are required on purpose**, and the gem depends on neither
   framework. Each gives a group or class `use_janus`, `each_variant` and `use_shape_recorder`.
2. **An RSpec suite is an example group, finalised in `after(:context)`. A Minitest suite is a class, finalised
   after the run.** Under Minitest a `finalise` that fails is written to standard error, and an exit hook makes
   the run exit 1.
3. **A variant is a test of its own through `each_variant`**, defined as the file loads. The engine's session
   starts then, as it does for Vitest's top-level `await`.
4. **A block's failed expectations are raised when the block ends**, whatever `aggregate_failures` is around it.
   When RSpec's failure notifier is not its default, the block runs in an aggregation of its own, so every
   failed expectation is still reported. It is in `execute` and in a provider's handlers, not in the
   integration: a suite that only requires `pact_janus` would otherwise write a wrong contract in silence. The
   notifier is `RSpec::Support`'s, which RSpec marks as private to its own gems, so a test holds it.
5. **A skip inside a block is not a failure.** It leaves `execute` with the variant unreported, and the engine
   withholds the contract.
6. **A forked process finalises what it ran.** It registers an exit hook when it runs its first test of a
   suite, and the engine merges its contract into the file. A failure there reaches the parent through a pipe
   opened before the fork, and fails the run. An engine started before a fork refuses calls made after it, since
   two processes would read each other's answers.
7. **`time` and `boolean`, called with no argument, are the framework's.** Every shape takes an argument, so a
   call without one was never a shape's.

## Alternatives considered

- **Finalise a Minitest class after its last test**, by counting the tests that have run. Rejected: a filter, a
  parallel executor and a fork each change what is counted, and a miscount writes a contract without the last
  test's interaction.
- **Report the failure as a Minitest result**, so it is in the summary. Rejected: the reporters have finished by
  `after_run`, and a plugin reporter that runs earlier sees a run whose tests are not all done in a fork.
- **Refuse `aggregate_failures` around `execute`.** Rejected: a suite that turns it on globally would have to
  turn it off for its contract tests, which would then report one failure at a time.
- **Rename the `time` shape in Ruby.** Rejected: every SDK spells it `time`, and `include PactJanus::Shapes` is
  how the style guide has a test written.

## Consequences

- A Minitest run writes its contracts at the end, and one class's withheld contract fails the whole run, naming
  the class.
- `each_variant` cannot be used in a run whose tests are forked. `execute` can.
- The three framework cases that are not one framework's own, and `framework/test-per-variant`, have an `rspec`
  and a `minitest` subject. The contract is the one the other seven frameworks write, byte for byte.
