---
type: log-entry
date: 2026-12-13T18:10
kind: Decision and code
issues: [366, 367]
---

Owner: connections to services and the display of BI data are decided by
the data confidentiality class of the service. Owner's choice for read
rights: a role key per class plus a per-service narrowing. Design, slices
and abuse table in [data access](/architecture/data-access.md); the pure
rules and keys are built.
