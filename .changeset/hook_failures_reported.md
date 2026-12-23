---
engine: minor
---

# A hook's failure is never silent

A hook that fails at `after-response` now fails its variant, as the lifecycle-hooks specification and the guide say it
does: the run passed, and only the hook's event said otherwise. **A run whose `after-response` hook has been failing
unnoticed will now fail**; `on-failure: warn` on the hook keeps it passing.

A `fail-exchange` policy where there is no exchange left to fail, at `state-teardown`, `before-verification` or
`after-verification`, is reported as a warning. So is a teardown that answers `unsupported`. The run's report said
nothing of them.
