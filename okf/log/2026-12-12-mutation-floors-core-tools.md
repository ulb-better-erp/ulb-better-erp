---
type: log-entry
date: 2026-12-12T23:50
kind: Fix
issues: [345]
---

Group B of the files below their mutation floor (core and tools) is back
above 80 %. New tests: the load test's stand-in server answers 406 for a
wrong `accept` and 400 below `/broken`, and checks pauses, retries, kept
captures and the iteration number; the night-culprit output moved into the
command wrapper; demo passwords renew only from a file; the outbox lease
and `outbox::check` (own test binary); metrics ages, counts and the
duration sum; OIDC endpoints and subject lookup; the registry's per-space
switches; names in role assignments; `migrate:safe` judges the child in a
tested function. Equivalent mutants are excluded with their reason in
`.cargo/mutants.toml`.
