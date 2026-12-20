---
type: log-entry
date: 2026-12-20T22:40
kind: Decision and code
issues: [667, 748]
---

The merge queue's mutation shards take at most 10 mutants each and at
most 10 run, the max-parallel of the job and half of the organisation's
runners (PR 905, decided without the owner). An entry with 136 mutants
had run 17 per shard at about 2 minutes a mutant, and one shard hit its
35-minute timeout. Slices beyond the tenth are not run in the queue: the
plan (.github/scripts/mutation-queue-shards.sh) lists them as deferred
with a warning and leaves them to the nightly full run. The alternative,
refusing entries above 100 mutants and asking for a split, stays open
for the owner. Rule in crates/xtask/tests/queue_shards.rs.
