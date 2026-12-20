---
type: log-entry
date: 2026-12-19T22:00
kind: Feature
issues: [376]
---

One DAG factory runs every deployed pipeline in Airflow (#376 part 3,
PIPE-06.2): plan without Airflow in `bi/dags/ulb_plan.py`, tested on
PostgreSQL and with stand-ins for Airflow. Two review rounds by an Opus
subagent found that a query runs as a login with the server's file
roles: SQL now calls only allowlisted functions and refuses nested
comments, field selection on expressions (`('/x'::text).pg_read_file`
read a file on PostgreSQL 16) and catalog names (P4).
