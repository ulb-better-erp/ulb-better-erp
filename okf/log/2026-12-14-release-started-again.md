---
type: log-entry
date: 2026-12-14T14:00
kind: Fix
---

Starting the workflow "Release" again while its pull request is still open
now replaces `release/<version>` with a fresh prepare from `main` and
reuses the open pull request, instead of failing on the push. Needed when
fragments land on `main` before the release pull request merges
([release](/ops/release.md)); test
`a_release_started_again_replaces_its_open_pull_request`.
