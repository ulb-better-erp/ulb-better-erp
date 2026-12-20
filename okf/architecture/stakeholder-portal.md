---
type: Architecture
title: Bundle stakeholder-portal
description: The slim page of stakeholders and product owners (#75, slice #76; STK-01, 02, 04, 05) - what it lists and shows, who are a requirement's parties, rights and abuse potential.
tags: [architecture, bundle, stakeholder-portal, requirements]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T04:30:00Z }
sources:
  - id: issue-76
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/76
    title: "stakeholder-portal: Slim stakeholder view with stages"
---

# Bundle stakeholder-portal

The page "Meine Anforderungen" (`/portal`) of stakeholders and product
owners (STK-02, STK-05). The design is on
[requirements](/architecture/requirements.md), section "Stakeholder
portal" (slice #76, built); the rules are in the crate
`ulb-bundle-stakeholder-portal`, the glue in
`src/bundles/stakeholder_portal/`.[^issue-76]

* **Parties [V]:** a writer of a requirement (`requirements.write`)
  names its stakeholders (at most 20) and one product owner. Only persons
  the writer sees (RCH-02) or who submitted a requirement to the space
  can be named; anyone else is refused like an unknown account. A named
  party reads the requirement like its submitter (#74): sections, stages,
  feedback, never a work item. The parties are stored by the bundle
  `requirements`; the doors are this bundle's.
* **Page [V]:** the requirements the account submitted or is named on,
  newest change first, each with why it is listed and per section the
  stage in plain words (STK-04) and the environment to see it on
  (STK-01). No ticket, board or work item, not even as a count, also for
  a product owner who is in the team (STK-05). A space with the bundle
  switched off takes its requirements off the page.

# Built in #76 [D]

Decided by Claude under the owner's delegation (2026-12-16: decide on the
basis of earlier decisions, the owner may revise); overridable.

* **Where to see a section (STK-01.2, `chain::place`):** on test the
  review app of an open merge request of a work item on test, else
  another available environment of such a work item that is not
  production; live a production environment of a live work item; before
  that nothing. Only available environments with an address count. The
  chain carries it for every reader, the portal shows it per section.
* **Parties:** table `requirement_parties` of the bundle `requirements`
  (`requirements::parties`); doors `stakeholder_portal.parties` (GET)
  and `stakeholder_portal.parties.update` (PUT, replaces the list) under
  `/api/requirements/{id}/parties`; panel "Für wen" on the requirement's
  page. Whom a writer may name: persons they see and submitters to the
  space, so outside people the team already deals with can be named.
* **Page:** `stakeholder_portal.requirements` (`GET
  /api/portal/requirements`) and `/portal` ("Meine Anforderungen" in the
  navigation for everyone, empty until one submits or is named), at most
  100 requirements; scenario `my-requirements`.
* **Roles apart (STK-02.3):** a stakeholder account outside the team gets
  `404` from the team's work items, board and tickets on both doors and
  as pages; nothing new was needed, a test proves it.

# Abuse potential [D]

| # | Risk | Answer | Test |
|---|---|---|---|
| S1 | A writer names any account to leak a requirement to it, or learns which accounts exist | Only persons the writer sees or submitters to the space; unknown and unseen accounts are refused alike (`422`); writers only, both doors | `only_writers_name_parties_and_only_persons_they_may_name`, `a_party_reads_only_the_requirements_it_is_named_on` |
| S2 | The parties' list names persons a viewer may not see | Each party is shown only to who sees that person (RCH-02) or knows them from the space's intake; naming keeps the parties the writer does not see | `parties_are_named_only_to_who_sees_them` |
| S3 | A stakeholder learns of the team's work items, tickets or boards through the page or as a party | The page and a party's view carry stages and environment links only; the team's commands and pages answer `404` to them | `the_stakeholder_page_shows_no_ticket_board_or_work_item`, `a_stakeholder_account_cannot_open_the_teams_boards_tickets_or_work_items`, `a_named_party_reads_stages_but_never_the_work_items` |
| S4 | One door offers what the other refuses | Every command runs through REST and MCP in one test | `every_portal_and_party_command_answers_alike_through_rest_and_mcp`, `the_switch_of_a_space_takes_its_requirements_off_the_page` |

[^issue-76]: Issue #76, slice decisions STK-01, STK-02, STK-04, STK-05.
