---
engine: minor
---

# The conformance corpus and the thinness audit take a Ruby SDK

A conformance case's `subjects` may name a Ruby file (`.rb`): an RSpec file whose examples are its tests,
each described by the case's name for it in words. The two cases with a subject per language,
`translation/regex-flags-refused` and `live/exchange-events-logged`, have one. An SDK in another language is
unaffected. `janus-spec.tar.gz` carries the new files.

`conformance/frameworks.json` names two more frameworks, `rspec` (`_spec.rb`) and `minitest` (`_test.rb`), both
Ruby's, and four framework cases have a subject for each.

`janus-sdk-gates thinness` counts Ruby's `#` and `=begin` comments as comments in a `.rb` file. It counted them
as code.
