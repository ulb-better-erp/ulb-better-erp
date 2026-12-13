---
type: log-entry
date: 2026-12-12T23:30
kind: Feature
issues: [34, 35]
---

Bundle `wiki`, first slice (#35, CHT-08, GRD-04): the wiki of a team space
is the GitLab group wiki of its team, edited in the platform and synced
both ways (outbox, pull every minute) ([wiki](/architecture/wiki.md)).
New console `gitlab:link` links a unit to a GitLab group, unchecked while
GitLab is not configured (described on [wiki](/architecture/wiki.md); `okf/architecture/gitlab-sync.md` is a shared hotspot).
