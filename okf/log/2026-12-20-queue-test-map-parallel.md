---
type: log-entry
date: 2026-12-20T10:30
kind: Decision and code
issues: [667, 748]
---

The merge queue's test map job ran into its 15-minute timeout on
2026-12-20 and cancelled every entry with Rust changes (PR 899): the
coverage run started about 150 test programs one after the other. Decided
without the owner (pipeline health, PIP-01 #667): the coverage script runs
the test programs and the coverage export one per core (locally about 2
instead of 9 minutes), the queue's timeouts become 20 minutes for the map
and 35 for the shards (still 60 with the gate). Against a repeat the
nightly measures the same run and is red above half the queue job's
timeout (job queue-budget, opens the nightly issue), and the script fails
when a test database copy keeps committed rows, since side by side the
program that meets them is chance (the workflow race tests left some).
The rest of #748 (longest needs path to the gate, shard load above 96
mutants, one `mutates()` helper, rulesets.md numbers) stays open there.
