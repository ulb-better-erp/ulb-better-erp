---
type: Requirements Map
title: Requirements map
description: Every module of the requirements file mapped to a bundle, with counts of decided, changed and partly open requirements.
tags: [requirements, bundles, traceability]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }
sources:
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: Anforderungen Stakeholder- und Workflow-Plattform (ULB), Stand 08.12.2026
---

# Counts

Counted from the `Status:` line of each requirement in [req] (script, not by
hand). 158 requirements; the 4 of module 17 (VOR) concern the concept phase,
not the product, so 154 product requirements.

| Prefix | Module | Total | decided | changed | partly open | Bundle |
|---|---|---|---|---|---|---|
| GRD | Principles, architecture | 15 | 14 | 1 | 0 | core, gitlab-sync, ai-mcp |
| BRD | Spaces, board, Kanban | 6 | 4 | 0 | 2 | spaces (core), board |
| WI | Work items | 11 | 9 | 1 | 1 | work-items |
| CHT | Chat, wiki, files | 8 | 6 | 0 | 2 | chat, wiki, files |
| ANF | Requirements management | 11 | 10 | 0 | 1 | requirements, approvals, penpot-link |
| STK | Stakeholder view | 5 | 5 | 0 | 0 | stakeholder-portal |
| SVC | Service engineering, catalog | 11 | 10 | 0 | 1 | service-catalog |
| TKT | Tickets, service management | 12 | 12 | 0 | 0 | tickets, mail-gateway, sla-workflows |
| AUT | Automation, AI | 12 | 10 | 2 | 0 | automation, ai-agent |
| STR | Strategy, portfolio, OKR | 10 | 9 | 0 | 1 | strategy-okr |
| FLV | Flight Levels, flow map | 12 | 11 | 0 | 1 | flight-levels |
| KAD | Kanban cadences | 10 | 9 | 0 | 1 | cadences-calendar |
| KAP | Capacity, forecast | 7 | 7 | 0 | 0 | capacity |
| KPI | Metrics, reports | 5 | 4 | 0 | 1 | metrics-reports |
| CRM | CRM | 10 | 9 | 1 | 0 | crm |
| RCH | Roles, rights | 3 | 3 | 0 | 0 | core (roles) |
| UX | Usability, design | 6 | 6 | 0 | 0 | core (shell), all bundles |
| VOR | Concept phase | 4 | 3 | 0 | 0 (1 done) | not product |
| ERP | ERP scope of 2026-12-08 (owner message, not in the file) | 7 | 7 | 0 | 0 | doctype-engine, personnel, skills, training, facilities, telephony |
| CHG | Changelog with reasons, owner message of 2026-12-09 ([changelog](/architecture/changelog.md)) | 7 | 6 | 0 | 1 | core (shell), release tooling |
| BRF | Flexible Kanban boards, owner message of 2026-12-09 ([flexible boards](/requirements/flexible-boards.md)) | 7 | 6 | 0 | 1 | board |
| CAT | Software catalog like Backstage, owner message of 2026-12-11 ([software catalog](/requirements/software-catalog.md)) | 5 | 5 | 0 | 0 | software-catalog |
| BI | BI platform: native dashboards by chat, pg_ducklake and Airflow, owner messages of 2026-12-13 and 2026-12-16 ([BI platform](/requirements/bi-platform.md)) | 16 | 10 | 1 | 5 | bi-platform |
| MIG | Stable migrations with IDs, owner message of 2026-12-09 ([migrations](/ops/migrations.md)) | 8 | 6 | 0 | 2 | release tooling, core |

# Which tool each module replaces **[V]**

* **Jira:** BRD, WI, TKT, AUT, parts of ANF. (Jira Service Management for TKT.)
* **Confluence:** CHT-06, CHT-08, ANF (documents with approvals), SVC (the
  "Confluence-Vorlage Servicekatalog", open question in [req] section 18).
* **SAP:** KAP, SVC-07, ERP-01 to ERP-07 (configurable like ERPNext).
* **OTRS:** TKT (TKT-01 [E]).
* **Not a replacement, new:** STR, FLV, KAD, KPI, CRM, STK.

# Assumptions of the prototype

Section 19 of [req] lists assumptions of the prototype. They are **not**
requirements ([req] says so). This bundle keeps them as [V] where a bundle
needs a default, and names them in the bundle page.
