---
type: log-entry
date: 2026-12-17T16:30
kind: Decision and code
issues: []
---

**[V]** The merge queue mutates the changed lines with the nightly's test
selection (PR 712). PR 671 was dequeued because all four shards ran into
their 50 minutes: without selection every app mutant reran the whole app
suite (about 5 minutes). Now job `mutation-map` makes the test map of the
merge group (shared coverage script) and sets one shard per 12 mutants, at
most 8; the shards set up the stand-in with the one shared script
`.github/scripts/mutation-select.sh`, which the nightly calls too. Map (15
minutes) and shards (40 minutes) stay below the queue's check timeout of 60.
The weekly full run without selection (Saturday night) stays the safety
net for what coverage cannot see. Regression tests:
`crates/xtask/tests/mutation_selection.rs` (every mutating job selects the
same way; the queue's mutation jobs fit the check timeout).
