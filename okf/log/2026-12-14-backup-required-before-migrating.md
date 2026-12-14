---
type: log-entry
date: 2026-12-14T08:00
kind: Fix
issues: [179]
---

Outside development, `migrate:safe` no longer migrates a database with
data without `--backup-dir`, and the Compose check refuses a service that
runs it without the option, so every production update takes a checked
backup first ([migrations](/ops/migrations.md) MIG-08,
[demo and maintenance](/ops/demo-and-maintenance.md)).
