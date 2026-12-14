---
type: log-entry
date: 2026-12-14T11:30
kind: Fix
issues: [179]
---

`backup:create` writes every table in primary key order instead of the
order its rows lie on disk. Vacuum and reused space move rows, so the same
content gave another file and checksum; the release pull request's
mutation baseline failed on that (`role_permissions differs after
restore`). Regression test `a_backup_does_not_depend_on_where_rows_lie_on_disk`
moves one row of every table on disk and expects identical checksums
([demo and maintenance](/ops/demo-and-maintenance.md)).
