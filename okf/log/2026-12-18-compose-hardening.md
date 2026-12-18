---
type: log-entry
date: 2026-12-18T10:05
kind: Code
issues: [597]
---

Every service of every Compose file is now checked for container
hardening (#597, PR 728): `cargo xtask compose-hardening` in the job
"Image", generalised from the BI rules. `db` and `db-v3` drop all
capabilities. Host paths come only from an allow-list; a new bind needs a
line there ([image and Compose](/ops/docker.md)).
