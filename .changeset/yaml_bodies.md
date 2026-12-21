---
engine: major
---

# YAML bodies are read as the document they hold

The engine has a built-in `yaml` content component, for `application/yaml`, `application/x-yaml`,
`text/yaml`, `text/x-yaml` and every `+yaml` type, in a whole body or a multipart part. A shape describes the
document's members, a mock serves it as YAML, and a failure names the member that differs. A body is one
document, read by YAML 1.2's core schema, so `no` is a string and `100.0` is a decimal. An unknown tag, a
merge key and `.inf` are read as far as they can be, with a `content-degraded` warning.

Two things to change when you move to it:

- **A contract that describes a YAML body or part as text no longer matches**, a `regex` on a `text/yaml`
  body or a `+yaml` part, say, because the body is now a document. Describe its members and record the
  contract again. For a whole body, declaring `text/plain` still reads it as text.
- **A declared component named `yaml` is refused** as `component-conflict`, since the name is now a
  built-in's. Give it another name; it is still asked before the built-in one.

A v1–v4 pact's YAML body is compared as before, as text or octets, by `janus verify` and in the contract
`janus upgrade` writes. A YAML part of a multipart body is the exception in the second: it converts with a
`body-not-parsed` finding and nothing asserted about it. A pact's body is also no longer decoded by a
component a project declares for its type, a CSV one for `text/csv`, say, which today's verifier never did.
