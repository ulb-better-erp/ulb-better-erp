---
type: log-entry
date: 2026-12-22T11:30
kind: Decision and code
issues: [376]
---

The warehouse keeps only tables of deployed pipelines: an hourly sweep
drops the rest and DuckLake forgets their rows, but only when the
platform's list is complete, so a lost role never wipes the layers.
Technical accounts never review V4 flags (B10, PR 988,
[page](/architecture/bi-pipelines.md)). Found while building: pg_ducklake
refuses subtransactions and keeps dropped rows until snapshots expire.
Reviewed twice by Fable. Decided without the owner [V].
