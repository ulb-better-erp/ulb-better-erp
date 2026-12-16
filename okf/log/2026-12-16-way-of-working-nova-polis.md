---
type: log-entry
date: 2026-12-16T23:50
kind: Decision
---

The owner's way of working from Nova Polis is taken over in his version of
2026-12-16 23:09 UTC ([way of working](/ops/way-of-working.md)): one file
and one issue per requirement (labels `anforderung`, `system: X`, links
checked both ways) with the status only as a `status:` label on the issue,
a deterministic five-level prioritisation in `cargo xtask queue`, "Part of #N" instead of
"Closes", documentation and code in separate pull requests, the 24-hour
rule, changed-line mutants in the merge queue, one nightly at 0:13 Berlin
with mutants, CodeQL and the load run, releases only after a green nightly,
new ratchets on cost per request, run time and runner minutes, images only
from `ghcr.io`, automatic patch and minor updates, model roles, recurring
runs of the coordinator and acceptance through weekly bot test rounds
reported as `testrunde` issues. The page
lists what already matched and the decisions that close the gaps; the
checks follow in their own pull requests.
