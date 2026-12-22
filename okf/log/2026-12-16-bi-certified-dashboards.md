---
type: log-entry
date: 2026-12-16T18:40
kind: Feature
issues: [417, 373]
---

Certified dashboards of bi-platform: reviewed files
`bi/dashboards/<space>/<name>.json`, embedded at build time and imported by
`bi:dashboards:import --author <e-mail>` (never automatic). A changed file
appends a version with origin `file`; persons get `403` on save and restore
and edit a copy through the builder. Demo dashboards moved to
`bi/demo-dashboards/` and come only with `demo:seed`. A test validates every
file of both folders against the semantic layer
([BI platform](/architecture/bi-platform.md)).
