---
type: log-entry
date: 2026-12-15T16:20
kind: Decision and code
---

The bundle table named capacity, a V3-only bundle, as a dependency of
service-catalog and cadences-calendar, both in zone N, although N never
calls V3 ([Zones](/architecture/zones.md), rule 3). The table now has a
column "Zone", and `cargo xtask queue` refuses a page where a bundle of
zone N depends on a V3-only one, or where the mermaid drawing shows other
dependencies than the table ([bundles](/architecture/bundles.md)). Both
dependencies are gone; SVC-07 stays with capacity, which reads the draft
from N. **[V]** service-catalog depends on approvals and workflows instead
of board: phase and sub-column of a draft are workflow states, approval at
a decision point moves it on, and the bundle shows its phases itself.
