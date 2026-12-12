---
type: log-entry
date: 2026-12-12T23:10
kind: Fix
issues: [304]
---

A complete mutation run held nearly all of the organisation's 20 runners
for hours, so pull requests fell out of the merge queue. The 32 shards now
run at most 9 at once (`max-parallel`), plus the zone V3 job, so a run
leaves half of the runners to pull requests; a workflow test keeps it so.
The night starts at 21:23 UTC, so the longer run ends before the working
day. Page: [CI](/ops/ci.md).
