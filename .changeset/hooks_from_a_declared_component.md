---
engine: minor
---

# A declared component can be a hook

A component a project declares may implement the `hook` interface, over the WASM binding or the
subprocess binding (ADR 0121), so a signing or authorisation hook can be versioned, pinned and signed
like any other component. A hook entry's `run: { kind: component, component: <name> }` finds it by its
name. Before, a declared component that implemented `hook` failed to load as `component-invalid`.

The engine reads what a hook component's handshake declares in `contributes.hook-points`:

- It runs the component only at the points the handshake declares. A configuration with an entry at any
  other point is refused before the run as `hook-unavailable`, whose `details` name the component and
  its points.
- It applies a change only if the handshake declares it at the point, as well as the entry listing it.
  Anything else is `hook-change-refused`.
- A handshake that implements `hook` and declares no hook point fails to load.

The built-in `oauth2` hook is held to the same rules. It runs at `before-verification` and
`before-request`, so a configuration that names it at another point is now refused, where before it was
skipped. `engine/hello` lists it among the in-tree components, and a declared component can no longer
take its name.

A component hook's call is bounded by the hook's deadline, not the component's `limits.deadline-ms`. A
call past it is reported as `timed-out`, not `errored`.
