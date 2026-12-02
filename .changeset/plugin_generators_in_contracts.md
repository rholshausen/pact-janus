---
engine: minor
---

# A pact plugin's generators are recorded in a contract

`janus upgrade` and a consumer session no longer drop a pact plugin's generators (ADR 0120). The bridge
contributes them as generators: a field-level one is `pact-plugin-<name>:generate-field` on its value,
and a content generator is `pact-plugin-<name>:generate-content` on the body. A verifier fills a
contract's request with them, and a mock fills its replies, so a field-level generator's value is fresh
in every reply too. An interaction that uses a plugin only for a generator in its response now names the
plugin.

A generator on a body carried as octets fills the whole body. A verifier now fills only the request, and
no longer reports a reply generator it could not fill.

`janus-plugin-bridge`'s handshake now lists these generators, so a contract that names them needs a
bridge from this release or later.
