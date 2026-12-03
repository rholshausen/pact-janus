---
engine: minor
---

# The built-in components answer `component/hello`, and `engine/hello` lists them

Each component compiled into the engine now answers `component/hello` with the handshake a WASM
component would give (ADR 0122). The engine reads everything it knows about a built-in from that
handshake, and checks it as it checks a declared component's. The built-ins are `json`, `xml`, `text`,
`form`, `multipart`, `http`, `oauth2` and `pact`, each at version 1.0.0.

`engine/hello`'s `components` capability gains `in-tree`, listing each built-in by the name, version and
interfaces its handshake declares, in name order. A host can see which components answer a requirement
without declaring them. `janus-engine.wasm` lists `http` as a matcher alone, because it has no HTTP
transport.

A `content-types` entry in a handshake may now be a structured syntax suffix pattern, such as
`application/*+json`. It matches any subtype of the type that ends in that suffix (RFC 6839).

Two behaviours change:

- The JSON component reads `application/json`, any `application/*+json` type and `application/graphql`.
  A type whose subtype only begins with `json`, such as `application/json-seq`, is no longer decoded as
  JSON.
- A declared component named `pact` is refused as `component-conflict`, because `pact` is a built-in's
  name. Before, it was refused only when it contributed generators.
