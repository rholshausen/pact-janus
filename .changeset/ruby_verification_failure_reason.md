---
ruby-sdk: patch
---

# A verification that ended before it verified anything says why

`VerificationFailedError`'s message has the engine's reason when a run ends early, as when a broker has no pacts for the
provider, or refuses its credentials. It said only that the verification had failed.
