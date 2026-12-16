---
type: log-entry
date: 2026-12-16T18:30
kind: Feature
issues: [420]
---

Pipeline format `ulb-pipeline/1` (#420, PIPE-02..08): parser, canonical
writer, rules, computed gold schemas (`ulb_pipeline::gold_tables` in the new crate `crates/pipeline`, for #411),
`cargo xtask bi-pipelines`, the IDE package `bi/sdk/ulb_pipelines` with
its parity check, and the demo pipeline `bi/pipelines/opac_tickets.py`.
Finding while building: the canonical form must follow Black's split
rules exactly (lists never hug several items, a lone `def` parameter gets
a trailing comma, an empty body is `...` on the `def` line); CI now
checks 2000 random pipelines against `ruff format`. The review found
five more: `WITH` on its own line, schema names hidden by quotes or
comments, docstrings whose lines share extra indentation, control
characters, and wide characters in titles; each has a test over its
whole class. Boundary tests for the mutation floor found one more:
a single list item too long for its line stays alone between the
brackets (Black cannot split it), where the writer had exploded it
([BI pipelines](/architecture/bi-pipelines.md)).

Finding at the merge queue: `okf/requirements/acceptance.md` had become a
shared list (edited by 6 of the last 40 merges). `requirement-tests` now
reads every page of type `Requirements Acceptance`, a row on two pages
fails, and the PIPE rows live on `acceptance-bi-pipelines.md`; later
feature areas add their own page instead of editing the main one.
