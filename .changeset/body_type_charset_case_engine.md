---
engine: patch
---

# A body's charset is compared in any case, as today's verifier compares it

A v4 body whose type has a charset (`text/plain; charset=UTF-8`), in an interaction with no
`Content-Type` header, failed a provider that answered with the same type, unless it wrote the charset
in lower case. Today's verifier passes it, and so does `janus verify` now. `janus upgrade` writes the
check so that it accepts either case, so upgrade such a pact again. Any other parameter's value still
has to be as written.
