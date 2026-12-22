---
type: log-entry
date: 2026-12-21T23:50
kind: Decision and code
issues: [663, 911, 667]
---

The nightly mutation run missed its gate: three mutants survived in
`src/events/log/commands.rs` and three shards ran above 75 % of their
timeout. The mutants sat in a second check of `before` that the input
schema (#882) had made unreachable; it is removed. Three tests that walked
the whole registry one entry after the other are split into parts that run
side by side (301 s to 86 s, measured locally), and a shard takes 165
mutants instead of 250 ([CI](/ops/ci.md)). Decided without the owner [V].
Saturday's run (#911) had failed on two limit tests with a running clock,
fixed before by #863 and #902.
