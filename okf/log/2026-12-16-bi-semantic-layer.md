---
type: log-entry
date: 2026-12-16T18:30
kind: Feature
issues: [411, 373]
---

Semantic layer of bi-platform: one YAML file per gold table in
`bi/semantic/`, embedded at build time (no hand-kept list). A measure is
data (`aggregate`, `column`), never SQL, so the layer cannot re-derive
what gold computes and only plain identifiers reach SQL (owner question
2026-12-16 16:27 UTC). Commands `bi_platform.models.index/show` show a
model only with its registered, visible dataset, without table or column.
YAML instead of the TOML of the first design: the bundle reuses the
catalog's YAML reader with limits ([BI platform](/architecture/bi-platform.md)).
