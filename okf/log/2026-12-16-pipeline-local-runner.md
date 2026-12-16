---
type: log-entry
date: 2026-12-16T19:30
kind: Feature
issues: [425]
---

Local runner for pipeline files (#425, PIPE-14): `bi/sdk/local_run.py`
prints one SQL script that fills bronze from JSON fixtures and builds
silver and gold with the file's own queries on plain PostgreSQL. A test
runs it on the demo pipeline and checks the gold rows. Finding while
building: the SDK accepted a file with no `pipeline(...)` header and no
node and returned an empty spec; it now refuses such a file, with a test.
