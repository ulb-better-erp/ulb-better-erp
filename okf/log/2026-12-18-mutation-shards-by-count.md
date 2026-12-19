---
type: log-entry
date: 2026-12-18T10:30
kind: Decision
issues: [758, 615, 667]
---

Pipeline health measure (way of working, "Pipeline health"; weekly
pipeline-health issue of PIP-01 is #667 until its job exists): the
nightly mutation run sizes its shards by the mutant count, one per 250
with test selection (41 on 2026-12-18), one per 60 without, and every
mutating cargo-mutants call stops a hanging mutant after 600 s instead
of 5 x baseline (1,221 s; 22 endless loops cost 20 minutes each that
night). A cancelled job now opens the nightly issue. Expected effect:
shards near 75 instead of 150 minutes, the selected night in about the
same wall time with 9 runners. Cost: the Saturday run without selection
takes about a day; Sunday's night waits for it. Page: [CI](/ops/ci.md).
