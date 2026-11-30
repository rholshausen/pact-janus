---
engine: minor
---

# A plugin pact could get the wrong verdict, and now gets the one today's verifier gives

**`janus verify` could give the wrong verdict on a pact that uses a plugin, including a false pass.** It
used a plugin only for an interaction whose `pluginConfiguration` named one, or that had a rule only a
plugin provides. Some plugins, such as MATT, return no configuration. The interaction's body was then
compared without the plugin, with no warning. Now a plugin the pact names also owns any body whose type
its content matcher claims, and any interaction whose `transport` is its own, as for today's verifier
(ADR 0116). `janus explain` and `janus upgrade` do the same. Verify these pacts again, and upgrade them
again if you have upgraded them.

When a plugin the pact names has no bridge, an interaction that does not say it needs a plugin is now
verified only if its body is absent, JSON, XML, a form, multipart or `text/plain`, and its transport is
HTTP or a message's. Otherwise it fails as `component-unavailable`, naming the plugin, where it used to
be compared without it.
