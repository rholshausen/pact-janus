---
engine: minor
---

# `contentType` and other type rules pass what today's verifier passes

`janus verify` decides a pact's `contentType` rule from the octets, as today's verifier does, wherever the rule is: a JSON
value (or the octets a string is the base64 of), a header, a multipart file or a whole body. Only JSON was detected, so a rule
of `image/png` or `text/plain` failed. The MIME database of the machine is not asked, so the verdict is the same on every one.

Three more kinds of rule now give today's verdict:

- `boolean` passes the JSON strings `"true"` and `"false"`.
- A number rule on a message's metadata passes a number, and **no longer passes a number written as text**.
- A number or boolean rule on a text body reads the text.

`janus upgrade` reports each `contentType` rule as `rule-narrowed`: a contract's `content-type` reads the type the content is
declared or labelled as, and the built-in components detect only JSON.
