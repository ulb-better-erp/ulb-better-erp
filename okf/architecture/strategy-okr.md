---
type: Architecture
title: Strategy and OKR
description: "Bundle strategy-okr (#97; #98, #99; STR-01, STR-03..10) - objectives and key results per organisation unit and period, contribution upwards, measures by the head, release by the unit above, check-in report, roadmap; rights and abuse potential."
tags: [architecture, bundle, okr, strategy, organisation]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T17:00:00Z }
sources:
  - id: issue-98
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/98
    title: "strategy-okr: Strategy, OKR and measures"
  - id: issue-99
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/99
    title: "strategy-okr: Check-in report and measure view"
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
| STR-07 | Kanban and OKR together | open, #62 |
| STR-08 | Central check-in report; the team checks in together | page `/okr/check-ins`, `strategy_okr.check_ins.store`, `ulb_bundle_strategy_okr::report::{may_check_in, trend}` |
| STR-09 | Measures shown clearly, work items only as numbers | `strategy_okr.measures.items.update`; overview field `items` (total, open, done) |
| STR-10 | Kanban boards and a roadmap for teams | page `/okr/roadmap` (measures by quarter, `ulb_bundle_strategy_okr::report::quarter`); the boards are the bundle `board` (#26) |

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
* **Check-in (STR-08, #99):** the team checks in together: every member
  of the key result's unit, and every writer of its OKR, records the value
  reached with a note (up to 1000 characters). The key result keeps the
  latest value. A check-in is no change of the plan: the release stays,
  and the one checking in does not become a writer of the set. The page
  `/okr/check-ins` is the central report: per key result the latest value,
  the change since the check-in before, the note and "Check-in fällig"
  when the last one is older than 14 days or missing (OKR teams check in
  weekly or every other week). A writer's value through
  `key_results.update` is recorded as a check-in without a note. The
  report names no person, only the day.
* **Work items of a measure (STR-09):** a writer of the unit names them by
  ID (at most 50), each one a work item the writer sees; unknown and unseen
  ones are refused alike (`422`). Readers see only numbers: total, open
  (GitLab state `opened`) and done (`closed`), never titles. The counts
  include work items a reader would not see, as numbers only, like the
  hidden parts of a cross-team measure (WI-09). Linking work is no change
  of the plan: the release stays. Only writers link [V]: measures come
  from the head (STR-04).
* **Roadmap (STR-10):** a measure may name a quarter inside its objective's
  period; `/okr/roadmap` shows every unit's measures in the quarters of the
  period, unplanned ones in a column of their own. Moving a measure is a
  change of the plan and takes the release back. The teams' Kanban boards
  are the bundle `board` (#26); the roadmap only says where to find them.
* **Visibility:** whoever sees a unit in the organisation chart
  (`OrgTree::can_see`, ORG-01) sees its OKR, released or not, with the
  state "Noch nicht freigegeben"; units hidden by a V4 flag stay hidden.
  Objectives are badges `OKR-<id>` for who sees their unit.
* **Limits:** 12 objectives per unit and period, 8 key results and 30
  measures per objective, 200 check-ins per key result, 50 work items per
  measure; titles 1 to 200 characters, descriptions up to 4000, notes up to
  1000; values up to 10^12 either sign.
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
| `strategy_okr.measures.store` / `.update` / `.destroy` | `POST /api/okr/objectives/{objective_id}/measures`, `PATCH`/`DELETE /api/okr/measures/{measure_id}` | as above |
| `strategy_okr.measures.items.update` | `PUT /api/okr/measures/{measure_id}/items` | as above; each work item seen by the writer |
| `strategy_okr.check_ins.store` | `POST /api/okr/key-results/{key_result_id}/check-ins` | a member of the key result's unit or `strategy_okr.write` there (`404` unseen, `403` otherwise) |
| `strategy_okr.releases.store` | `POST /api/okr/releases` | `strategy_okr.release` on the unit directly above, not a writer (`403`); `422` for the root and a unit without objectives |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| O1 | Rights bypass through REST or MCP | One command per door; refusals compared on both doors, writes run through both | `an_objective_contributes_only_upwards_and_only_its_units_head_writes_it`, `every_write_command_refuses_alike_on_both_doors` |
| O2 | A department head releases their own OKR, or a sibling head does | The key must hold on the unit directly above; heads of the unit or a sibling do not hold it there | `the_unit_directly_above_releases_and_never_its_writer`, `the_division_releases_the_department_okr_and_a_change_takes_it_back` |
| O3 | Someone releases what they wrote themselves | Writers of any part of the set are refused | `the_division_releases_the_department_okr_and_a_change_takes_it_back` |
| O4 | A plan is changed after the release and still shows as released | Every plan write deletes the release in the same transaction | `the_division_releases_the_department_okr_and_a_change_takes_it_back` |
| O5 | Another institute learns a unit's plans or that an objective exists | `404` alike for unknown and unseen objectives and units; badges only for who sees the unit | `the_strategy_breaks_down_into_objectives_with_key_results_per_unit`, `an_objective_contributes_only_upwards_and_only_its_units_head_writes_it` |
| O6 | An objective hijacks another unit's objective as its parent, or a hidden one | Only an objective of a unit above, in a containing period, that the writer sees | `an_objective_contributes_only_to_one_above_in_a_containing_period`, `an_objective_contributes_only_upwards_and_only_its_units_head_writes_it` |
| O7 | A team member writes measures or objectives of the department | `strategy_okr.write` on the unit | `the_department_head_derives_measures_below_an_objective` |
| O8 | Mass objectives, key results or measures | Limits per unit, period and objective, checked under the organisation lock; the write limit per account applies | `bad_input_is_refused_alike_and_limits_hold`, `every_write_command_is_limited_per_account_on_both_doors` |
| O9 | Values that overflow or are not numbers | Finite, at most 10^12, stored in thousandths | `values_are_kept_in_thousandths`, `bad_input_is_refused_alike_and_limits_hold` |
| O10 | A member of another unit checks in, or someone of another institute learns the key result exists | Members of the unit and writers only (`403`); `404` for an unseen key result | `the_team_checks_in_together_and_the_report_shows_the_trend`, `the_whole_team_and_its_heads_check_in_but_no_other_team` |
| O11 | Work item titles of another team or institute leak through a measure | Readers get counts only; a writer links only work items they see, unknown and unseen refused alike | `a_measure_shows_its_work_items_only_as_numbers` |
| O12 | Check-ins flood a key result, or a note carries control characters | 200 check-ins per key result under the organisation lock (also for a writer's value), notes up to 1000 characters without control characters | `check_ins_refuse_bad_input_alike_and_are_limited` |
| O13 | A measure is moved on the roadmap after the release and still shows as released | A change of the quarter is a change of the plan and takes the release back | `measures_are_planned_by_quarter_for_the_roadmap` |
| O14 | An objective flagged "möglicherweise V4" (SEC-06) stays readable or writable through an OKR door | `visible_objective` asks `v4_flags::ensure_visible`; the overview and the resolver drop flagged objectives; key results and measures open their objective first | `a_flagged_artifact_is_hidden_at_every_door_of_its_type`, `every_door_and_type_is_classified` |

# Demo data

`demo:seed` (set `strategy-okr`) gives the Direktion the strategy "Offene
Wissenschaft stärken" for the current year; Dezernat 1 and Abteilung 1.1
contribute to it with key results and two measures, both released; the
Stabsreferat keeps an objective of its own, not yet released. Every key
result with a value has one check-in of the team; the department's
measures are planned for the first and second quarter, the first with two
work items of Team 1.1.1 (one open, one done). anna.weber (Leitung
Abteilung 1.1) writes the department's OKR on `/okr`; the report is on
`/okr/check-ins`, the roadmap on `/okr/roadmap`.
