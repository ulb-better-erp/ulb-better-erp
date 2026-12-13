---
type: log-entry
date: 2026-12-13T19:00
kind: Code
issues: [375]
---

Superset, Airflow and the pg_ducklake warehouse run as their own Compose
services (`compose.bi.yaml`) with per-consumer secrets, own networks and a
memory budget, checked by `cargo xtask bi-compose` and a smoke test in the
new CI job "BI platform". Findings: pg_ducklake ignores SELECT grants on
DuckLake tables, so gold is plain Postgres; its file roles make the
pipeline login the warehouse's administrator, so Superset's metadata got
its own server ([Docker](/ops/docker.md)).
