---
type: log-entry
date: 2026-12-13T02:30
kind: Feature
issues: [339]
---

The lead of an entity's owning team proposes changes of its
`catalog-info.yaml` on the entity page; the outbox turns each into a
branch, one commit and a merge request in the entity's GitLab project,
never merged by the platform. `demo:seed` now runs under an advisory lock
([software-catalog](/architecture/software-catalog.md)).
