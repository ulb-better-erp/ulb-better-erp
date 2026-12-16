---
type: log-entry
date: 2026-12-16T23:58
kind: Decision
---

The recurring runs of the way of working are set up as scheduled tasks of
the project ([appointments](/ops/appointments.md)): work loop every 2 hours
with at most 4 building threads from `cargo xtask queue`, Opus review every
night at 3:30 Berlin (security and quality apart, each merged pull request
alone plus one call on the interplay), Fable pattern analysis on Thursday
(security) and Monday (quality), bot test round on Wednesday, and the
one-off review of the existing code. New labels: `review: sicherheit`,
`review: qualität`, `musteranalyse`, `altbestand`.
