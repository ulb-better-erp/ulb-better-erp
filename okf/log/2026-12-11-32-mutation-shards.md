---
type: log-entry
date: 2026-12-11T18:20
kind: Fix
issues: [304]
---

The run by hand after the memory limit lost no runner, but its shards took
up to 145 minutes, above the gate's 75 % of 180 (the test suite has grown:
baseline test 92 s in the morning, 129 s in the afternoon). The mutation run
now has 32 shards instead of 24. Page: [CI](/ops/ci.md).

The 32 shards run at most 9 at once (`max-parallel`), plus the zone V3 job,
so a run leaves half of the organisation's 20 runners to pull requests; a
complete run had pushed pull requests out of the merge queue. The night now
starts at 21:23 UTC, so the longer run ends before the working day.
