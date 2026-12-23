---
type: log-entry
date: 2026-12-20T17:40
kind: Decision and code
issues: [667, 748]
---

Follow-up to the queue test map entry of the same day (PR 902), decided
without the owner. The nightly's budget for the coverage run is three
quarters of the queue job's timeout, not half: the queue and the nightly
both start without a rust cache and took 653 and 756 s, so half would
have turned every night red; three quarters is the gate's rule for
shards. The queue and the nightly shards run `--baseline skip`: the
baseline has no mutant, so the test selection does not apply and it ran
the whole suite, which outgrew the 600 s per mutant and failed an entry
before any mutant ran. The suite has passed by then ("Rust lint and
tests" of the same merge group). Rule in
crates/xtask/tests/mutation_baseline.rs. Still open in #748: mutants
whose selected tests run longer than 600 s end as timeouts, untested.
