---
type: log-entry
date: 2026-12-16T16:45
kind: Decision
---

BI pipelines are built as nodes in the platform and as Python in an IDE
on the same file (owner, 2026-12-16 16:30 UTC; PIPE-01..14). Decided
under the owner's delegation: one restricted Python file per pipeline,
one function per node, parameter names as edges; parsed statically,
written back canonically; Airflow runs them through one DAG factory
([BI pipelines](/architecture/bi-pipelines.md)).
