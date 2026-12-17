---
type: log-entry
date: 2026-12-17T00:50
kind: Feature
issues: [376]
---

Warehouse layers and gold readers (#376, first part): schemas bronze,
silver, gold_v1, gold_v2 and the logins `bi_read_v1`, `bi_read_v2`
(read-only, 20 s, URLs for the platform in `bi-secrets/platform/`). The
BI smoke test tries every reader on every layer and refuses any login but
the pipeline's with a file or DuckLake role (B4). Finding: DuckLake
refuses the type `jsonb`, so bronze rows are `doc json`.
