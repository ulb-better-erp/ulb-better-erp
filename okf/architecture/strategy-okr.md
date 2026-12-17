---
type: Architecture
title: Strategy and OKR
description: "Bundle strategy-okr (#97; #98, #99; STR-01, STR-03..10) - objectives and key results per organisation unit and period, contribution upwards, measures by the head, release by the unit above; rights and abuse potential."
tags: [architecture, bundle, okr, strategy, organisation]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T17:00:00Z }
sources:
  - id: issue-98
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/98
    title: "strategy-okr: Strategy, OKR and measures"
  - id: requirements
    resource: /requirements/source-2026-12-08.md
    title: Requirements STR-01 to STR-10
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| STR-01 | Portfolio with strategy and OKR management | page `/okr`, `strategy_okr.index`; objectives, key results with progress per unit and period |
| STR-03 | The directorate sets the strategy with the divisions; measures arise between divisions and department heads | objectives of the root are the strategy; `ulb_bundle_strategy_okr::may_contribute`; key `strategy_okr.write` on the unit and every unit above |
| STR-04 | OKR as a strategy tool; measures come from the department head breaking the work down | measures below an objective, written with `strategy_okr.write` (the role "Leitung"), not by the team |
| STR-05 | Staff units have objectives of their own | any unit sets objectives; contribution is optional |
| STR-06 | Measures derived bottom-up; the division releases the department's OKR | `strategy_okr.releases.store`, `ulb_bundle_strategy_okr::check_release` |
| STR-07..10 | Kanban and OKR together, check-in report, measure view, boards and roadmap | open, #62, #290, #99 |

# Design [V]

Decided by Claude under the owner's standing rule of 2026-12-16 (decide on
the basis of earlier decisions, the owner may revise):

* **Objective:** belongs to one organisation unit and one period: a year
  (`2027`), a half (`2027-H1`) or a quarter (`2027-Q3`). The objectives of
  the root (Direktion) are the strategy (STR-03). Every other unit, staff
  units included (STR-05), sets objectives of its own and may name one
  objective it contributes to: of a unit strictly above it, in a period
  that contains its own (`may_contribute`). So the strategy breaks down
  without being handed down as orders (STR-06: "von unten abgeleitet").
* **Key result:** a title, an optional unit (`%`, `Anzahl`, `ms`), a
  baseline and a target that differ, and the value reached (check-in).
  Progress is the share of the way from baseline to target, 0 to 100 %,
  in either direction (a response time going down counts as progress).
  Values are stored in thousandths, so equal values compare exactly.
* **Measure:** a title and a description below an objective; work items
  are linked by naming them (`WI-12`), as everywhere (#11).
* **Release (STR-06):** the OKR of a unit for a period is released by a
  holder of `strategy_okr.release` on the unit directly above; the root's
  strategy needs none. Whoever wrote any part of the set (objective, key
  result, measure) never releases it, so a division head who edited the
  department's objectives leaves the release to the directorate. Any change
  of the plan takes the release back; a check-in of a value reached does
  not. This is the bundle's own rule, not a rule of the bundle
  `approvals`: approvals bind a role to an artifact type or space and do
  not know "the unit directly above", which is what STR-06 asks for.
* **Visibility:** whoever sees a unit in the organisation chart
  (`OrgTree::can_see`, ORG-01) sees its OKR, released or not, with the
  state "Noch nicht freigegeben"; units hidden by a V4 flag stay hidden.
  Objectives are badges `OKR-<id>` for who sees their unit.
* **Limits:** 12 objectives per unit and period, 8 key results and 30
  measures per objective; titles 1 to 200 characters, descriptions up to
  4000; values up to 10^12 either sign.
* **Class:** every table V2 (plans of units, no person); no command names
  an account (`ShowsNoPersons`).

# Commands

| Command | Door | Rights |
|---|---|---|
| `strategy_okr.index` | `GET /api/okr?period=` | everyone signed in; only units they see |
| `strategy_okr.objectives.store` | `POST /api/okr/objectives` | `strategy_okr.write` on the unit (`404` for a unit not seen, `403` without the key) |
| `strategy_okr.objectives.update` / `.destroy` | `PATCH`/`DELETE /api/okr/objectives/{objective_id}` | as above, on the objective's unit |
| `strategy_okr.key_results.store` | `POST /api/okr/objectives/{objective_id}/key-results` | as above |
| `strategy_okr.key_results.update` / `.destroy` | `PATCH`/`DELETE /api/okr/key-results/{key_result_id}` | as above |
| `strategy_okr.measures.store` / `.destroy` | `POST /api/okr/objectives/{objective_id}/measures`, `DELETE /api/okr/measures/{measure_id}` | as above |
| `strategy_okr.releases.store` | `POST /api/okr/releases` | `strategy_okr.release` on the unit directly above, not a writer (`403`); `422` for the root and a unit without objectives |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| O1 | Rights bypass through REST or MCP | One command per door; refusals compared on both doors, writes run through both | Open, #98 |
| O2 | A department head releases their own OKR, or a sibling head does | The key must hold on the unit directly above; heads of the unit or a sibling do not hold it there | Open, #98 |
| O3 | Someone releases what they wrote themselves | Writers of any part of the set are refused | Open, #98 |
| O4 | A plan is changed after the release and still shows as released | Every plan write deletes the release in the same transaction | Open, #98 |
| O5 | Another institute learns a unit's plans or that an objective exists | `404` alike for unknown and unseen objectives and units; badges only for who sees the unit | Open, #98 |
| O6 | An objective hijacks another unit's objective as its parent, or a hidden one | Only an objective of a unit above, in a containing period, that the writer sees | Open, #98 |
| O7 | A team member writes measures or objectives of the department | `strategy_okr.write` on the unit | Open, #98 |
| O8 | Mass objectives, key results or measures | Limits per unit, period and objective, checked under the organisation lock; the write limit per account applies | Open, #98 |
| O9 | Values that overflow or are not numbers | Finite, at most 10^12, stored in thousandths | Open, #98 |

# Demo data

`demo:seed` (set `strategy-okr`) gives the Direktion the strategy "Offene
Wissenschaft stärken" for the current year; Dezernat 1 and Abteilung 1.1
contribute to it with key results and two measures, both released; the
Stabsreferat keeps an objective of its own, not yet released. anna.weber
(Leitung Abteilung 1.1) writes the department's OKR on `/okr`.
