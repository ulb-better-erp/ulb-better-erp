---
type: log-entry
date: 2026-12-18T00:30
kind: Decision and code
issues: [595]
---

Every container image now comes from `ghcr.io` (#595, PR 718). External
images are listed in `.github/mirror-images.txt` and copied digest for
digest by CI to `ghcr.io/ulb-better-erp/mirror`; the Docker Hub exception
for pgducklake is gone. Decided without the owner: pulls log in, since
the mirror packages are private; `crane` instead of `skopeo`, which
refused airflow's manifest list with preserved digests. Follow-up: #721
(Renovate and the mirror) ([image sources](/ops/docker.md)).
