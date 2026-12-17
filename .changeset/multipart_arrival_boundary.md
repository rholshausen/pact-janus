---
engine: patch
---

# A multipart body is split at the boundary it is labelled with

A multipart body whose content type names a boundary is now split at it, whatever boundary the contract
declares. Before, a contract that named a boundary refused every arrival with another, including a
consumer's own HTTP client sending form data, and said only `incomplete multipart stream`. A body that
still does not split now says which boundary it was split at, and which its first delimiter line names.
A consumer that relies on one boundary pins it on the message's `contentType` metadata or the
`Content-Type` header (ADR 0133).
