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
portal" (slice #76, in progress); the rules are in the crate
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

# Abuse potential [D]

| # | Risk | Answer | Test |
|---|---|---|---|
| S1 | A writer names any account to leak a requirement to it, or learns which accounts exist | Only persons the writer sees or submitters to the space; unknown and unseen accounts are refused alike (`422`); writers only, both doors | Open, #76 |
| S2 | The parties' list names persons a viewer may not see | Each party is shown only to who sees that person (RCH-02) or knows them from the space's intake; naming keeps the parties the writer does not see | Open, #76 |
| S3 | A stakeholder learns of the team's work items, tickets or boards through the page or as a party | The page and a party's view carry stages and environment links only; the team's commands and pages answer `404` to them | Open, #76 |
| S4 | One door offers what the other refuses | Every command runs through REST and MCP in one test | Open, #76 |

[^issue-76]: Issue #76, slice decisions STK-01, STK-02, STK-04, STK-05.
