---
type: log-entry
date: 2026-12-23T04:30
kind: Decision and code
issues: [376]
---

The last gaps of the medallion layers are closed in PR 1074. A source
whose class the zone does not admit counts as V4 and is swept (B5). The
warehouse is the connection `bi-warehouse`: Airflow's technical account
gets a pipeline only up to its clearance, which starts at V1 (B6). Every
pipeline file runs on both databases, and a record the API no longer
answers is in no layer after one run (AC6, AC7)
([page](/architecture/bi-pipelines.md), [abuse rows](/architecture/bi-platform.md)).
Decided without the owner [V]: `bi-warehouse` starts at V1, operators
clear it for V2 after the update; the validator stays the boundary of
the pipeline login (P4). Gap analysis and final review by Fable; a new
finding is #1041.
