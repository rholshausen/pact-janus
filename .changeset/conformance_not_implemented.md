---
engine: minor
---

# A conformance report may name the primitives its SDK does not implement

`janus-sdk-gates conformance check` reads a report's `sdk.not-implemented`, a list of the behavioural
specification's primitive ids, and does not hold the report to a case that covers any of them (ADR 0125).
It holds the report to every other case, as before, and prints how many cases each report left out and
for which primitives. A name that is no primitive is refused. A report without the member is checked as
it always was. It is for an SDK built a side at a time: the Rust SDK names the provider side's nine
primitives until it implements them.

A conformance case's `subjects` may name a Rust test file (`.rs`), and the two cases with subjects,
`translation/regex-flags-refused` and `live/exchange-events-logged`, have one. An SDK that runs the corpus
and is not written in Rust is unaffected. `janus-spec.tar.gz` carries the new files.
