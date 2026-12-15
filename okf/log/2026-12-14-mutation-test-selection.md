---
type: log-entry
date: 2026-12-14T23:30
kind: Code
issues: []
---

The nightly mutation run tests every mutant only against the test programs
that execute its function, from a coverage map built at the start of the
run ([CI](/ops/ci.md)). Saturday night and a run with `full` keep testing
every program for every mutant, as the safety net for what coverage cannot
see.
