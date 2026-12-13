---
type: log-entry
date: 2026-12-13T10:00
kind: Feature
issues: [337]
---

The software catalog reads the `catalog-info.yaml` of every project of a
linked team from GitLab, every 15 minutes and on demand, one request per
unchanged file. Files that are gone or broken leave their entities as
orphans; a reference two files declare stays with the first and both show
the conflict ([software-catalog](/architecture/software-catalog.md)).
