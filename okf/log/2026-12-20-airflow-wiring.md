---
type: log-entry
date: 2026-12-20T02:00
kind: Feature
issues: [376]
---

Airflow reads the deployed pipelines from the platform (#376 part 4):
`bi:airflow-token` writes the reader token of Airflow's technical account
into the shared `airflow-api` directory of `bi-secrets`, the factory calls
the platform's proxy with the platform's Host, and the BI smoke test runs
the demo pipeline's plan on the warehouse. The Opus final check found that
the token would have had the app's group, unreadable for Airflow: the
directory is now setgid with group 0 and the command checks the group.
