---
type: log-entry
date: 2026-12-16T17:30
kind: Feature
issues: [98]
---

Bundle `strategy-okr`, #98 (STR-01, STR-03 to STR-06): objectives with
key results per organisation unit and period on `/okr` and
`strategy_okr.*`; the root's objectives are the strategy, objectives below
contribute upwards only, measures come from the unit's head, and the unit
directly above releases a unit's OKR (never its writer; a change of the
plan takes the release back). See
[strategy-okr](/architecture/strategy-okr.md).
