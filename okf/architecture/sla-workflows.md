---
type: Architecture
title: SLA workflows
description: Bundle sla-workflows (#46; #47; TKT-05.4, TKT-07, TKT-08) - the central catalog of request categories with their flow and SLA, deadlines in service hours, the category of a ticket; rights and abuse potential.
tags: [architecture, bundle, sla-workflows, tickets, sla]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T19:00:00Z }
sources:
  - id: issue-47
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/47
    title: "sla-workflows: Flows and SLAs per category, central catalog"
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08, section 7
  - id: conflicts
    resource: /requirements/conflicts.md
    title: Conflict C11 (flows by the service team vs central)
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| TKT-05 (SLA part) | The SLA, with further conditions, sets a ticket's deadline | `ulb_bundle_sla_workflows::sla`, command `tickets.category.update` |
| TKT-07 | Flows per category or SLA; a guest's VPN access needs no test step | `ulb_bundle_sla_workflows::category`, workflows hook `WorkflowChooser` |
| TKT-08 | Flows and SLAs kept centrally | table `sla_categories`, page `/sla-categories`, key `sla_workflows.manage` |

# Design [V]

Proposed by Claude under the owner's delegation; overridable.

* **One central catalog** (TKT-08, conflict C11 [^conflicts]): a category has
  a name, the workflow its tickets run on (none: the workflow bound to
  tickets) and an SLA. Every signed-in account reads it; editing needs the
  key `sla_workflows.manage` on the root unit, a key for a role the
  service team can hold. At most 200 categories.
* **SLA** (TKT-05 [^source]): the time to resolve, counted around the clock
  or only in service hours: weekdays, the hours of the day and holidays, on
  the wall clock of Europe/Berlin (summer time moves nothing). The page and
  the API show it in German words, such as "8 Stunden in den Servicezeiten
  Montag bis Freitag 8:00 bis 16:00".
* **Category of a ticket**: the service team sets it
  (`tickets.category.update`); the ticket's SLA deadline is computed from
  its arrival and written through `set_sla_deadline`, so a deadline set by
  hand keeps winning. A changed SLA reaches a ticket when its category is
  set again **[V]**. The requester never reads the category.
* **Flow per category** (TKT-07): workflows asks a `WorkflowChooser` of the
  artifact type before a document starts; tickets registers one that
  answers with the workflow of the ticket's category. A flow that started
  keeps its version. The demo has "VPN-Zugang" (flow with a test step) and
  "VPN-Zugang für Gast" (the same without it).
* **Dependencies**: tickets uses sla-workflows, never the other way round
  ([bundles](/architecture/bundles.md)); the catalog knows no ticket.

# Closing package (#46)

How the bundle meets the acceptance criteria every bundle shares
([bundles](/architecture/bundles.md)):

| Criterion | Where it holds |
|---|---|
| All slices closed | #47 (PR 429) merged |
| The switch blocks an action and a view | Generic over every bundle: `every_switch_blocks_every_command_and_view_of_its_bundle` |
| Every command on REST and MCP | Generic: `every_get_command_answers_alike_on_both_doors`, `every_write_command_refuses_alike_on_both_doors`; `tests/sla_workflows.rs` compares both doors per command |
| Abuse potential completed | The section below, L1 to L6; `cargo xtask abuse-tests` checks every named test |
| Playwright | `e2e/tests/sla.spec.ts`: the catalog keeps categories and a ticket takes its deadline from its category |
| Requirement criteria | TKT-05.4, TKT-07.1 to 07.3, TKT-08.1 to 08.3 `test` ([acceptance](/requirements/acceptance-sla-workflows.md)) |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| L1 | Someone without the role changes flows or SLAs of every team | `sla_workflows.manage` on the root unit, checked on both doors | `only_a_holder_of_the_central_role_edits_the_catalog` |
| L2 | A requester changes the category to shorten or drop a deadline, or reads it | Category only for the service team (`403` for the requester, removed from every requester view) | `a_category_sets_the_sla_deadline_and_the_flow_of_a_ticket` |
| L3 | A crafted SLA loops forever or overflows | Time to resolve at most 90 days, at most 60 holidays, hours within a day, a bounded walk over the calendar | `the_check_names_what_is_wrong`, `the_time_to_resolve_is_bounded`, `an_sla_lists_a_bounded_number_of_holidays` |
| L4 | Mass categories or a name twice | At most 200 in one statement, names unique (`409`) | `only_a_holder_of_the_central_role_edits_the_catalog` |
| L5 | Two choosers make the flow of a type ambiguous | At most one chooser per type | `every_artifact_type_has_at_most_one_workflow_chooser` |
| L6 | One door offers what the other refuses | Every command on REST and MCP in the tests | `only_a_holder_of_the_central_role_edits_the_catalog` |
