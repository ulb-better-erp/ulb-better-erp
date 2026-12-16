---
type: log-entry
date: 2026-12-17T00:30
kind: Decision
---

The 154 product requirements of the requirements file of 2026-12-08 are
now one file each, `okf/requirements/<group>/<ID>.md`, with the owner's
text word for word and the acceptance criteria, and one issue each (#435 to
#588, labels `anforderung` and `system: <bundle>`); GRD-02 and GRD-05 are
closed as `status: abgelehnt`, the four VOR entries got no file
([way of working](/ops/way-of-working.md)). [CI](/ops/ci.md) describes the
checks that follow in their own pull request: `cargo xtask pr-rules`,
`cargo xtask requirements`, the changed-line mutants of the merge queue,
and the daily full run at 23:13 UTC with CodeQL that a release needs green.
