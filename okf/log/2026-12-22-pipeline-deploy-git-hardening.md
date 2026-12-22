---
type: log-entry
date: 2026-12-22T20:30
kind: Decision and code
issues: [866, 913, 1003]
---

Four eyes now count every version written since the last deployed one,
and a deploy names the version reviewed; stored versions are checked by
today's rules before they are deployed or run. The Git import takes the
default branch and every push fact from GitLab, and GitLab request paths
are fully encoded (PR 1026, [page](/architecture/bi-pipelines.md)).
Designed and reviewed with Fable. Decided without the owner [V].
