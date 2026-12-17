---
type: log-entry
date: 2026-12-17T02:00
kind: Decision
issues: [90, 46, 292]
---

Closing packages of the bundles `service-catalog` (#90) and
`sla-workflows` (#46): their slices are merged (PR 408, PR 429), and both
pages map each shared acceptance criterion to the tests that hold it.
Under the owner's delegation of 2026-12-16, the open questions of #292 are
decided [V]: the mandatory fields per decision point stay as the field
table has them, and service families and groups stay open suggestion
lists. See [service catalog](/architecture/service-catalog.md) and
[SLA workflows](/architecture/sla-workflows.md).
