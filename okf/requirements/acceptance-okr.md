---
type: Requirements Acceptance
title: Acceptance criteria of strategy and OKR
description: The STR requirements of the bundle strategy-okr split into testable criteria with their release scope; kept apart from the main acceptance page so feature lanes do not edit one shared list.
tags: [requirements, release, tests, acceptance, okr, strategy]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T23:40:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The design is on
[strategy-okr](/architecture/strategy-okr.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| STR-01.1 | Objectives with key results per unit and period; progress from baseline to target; everyone of the organisation reads them | test |
| STR-01.2 | Portfolio: the initiatives and measures of all units in one list with their owner, state and the objective they serve | gap #526 |
| STR-03.1 | The directorate sets the strategy; objectives below contribute only to an objective of a unit above in a containing period; the unit's head and the heads above write them | test |
| STR-03.2 | Initiatives are written by a division together with its department heads, below the strategy | gap #528 |
| STR-04.1 | Measures below an objective come from the head of its unit, not from the team | test |
| STR-05.1 | A staff unit keeps objectives of its own, released by the directorate | test |
| STR-06.1 | The unit directly above releases a unit's OKR, never the unit itself nor whoever wrote it; a change of the plan takes the release back, a check-in does not | test |
| STR-08.1 | The team and the heads above check in together on one central report; another team cannot; the report shows each key result's last value, its change and whether it is stale | test |
| STR-09.1 | A measure shows its work items only as numbers (total, open, done), never their details | test |
| STR-10.1 | Measures are planned by quarter inside the objective's period and shown on the team's roadmap | test |
| STR-10.2 | From a measure on the roadmap the team opens the Kanban board of its work items | gap #535 |
