---
engine: minor
---

# A contract's `content-type` shape detects images, documents, archives, XML, HTML and text

Only JSON was detected, so a `content-type` of `image/png` passed only octets labelled `image/png`, and a pact
that `janus upgrade` converted could fail its own example. Now:

- Binary types are detected by their first bytes, and XML, HTML and plain text by their content.
- `application/octet-stream` counts as no type, so content labelled so is examined. Any other label is still
  taken at its word.
- A JSON string is also read as the octets it is the base64 of, so a member can be an `image/png`.

A message whose producer states no type is now read as a document when it is XML, and as text when it is HTML, where
each was read as octets.

`janus upgrade` says so when a pact's `contentType` rule contradicts the label the pact gives the content, because no reply
passes the converted contract.

For component authors: `content/detect` is now sent `hint`, the type being asked about. The detector of binary types is a
new built-in component, `binary`, so a declared component can no longer have that name.
