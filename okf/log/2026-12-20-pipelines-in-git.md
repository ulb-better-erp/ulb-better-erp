---
type: log-entry
date: 2026-12-20T09:00
kind: Feature
issues: [424]
---

Pipelines in a GitLab repository (#424, PIPE-13): a verified push to the
default branch imports the changed `pipelines/` files as versions of the
pusher's linked account, in canonical form; a push the account may not
save imports nothing and gets a comment on the commit; a Git-linked
pipeline changes only by merge request. Details on
[BI pipelines](/architecture/bi-pipelines.md).
