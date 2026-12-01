---
engine: minor
typescript-sdk: patch
jvm-sdk: patch
---

# A declared component can contribute generators and variant dimensions

A handshake that contributes `generators`, or declares an operator's `variant-facet`, now loads, where it
was refused as `component-invalid` (ADR 0119). A shape's `generator` can name a declared component's
generator. Its value is fresh each time, and the contract records the example. A value the shape does not
admit is not used.

`matcher/variant-space` is asked about each node of an operator with a facet. A point's `members` narrow
the operator, its `value` is what is served, and a verification holds the provider to the recorded point.
A variant that records a point its component no longer declares fails. The component author guide has a
section on each.

In the SDKs, the generated binding for a variant-space point has `members`.
