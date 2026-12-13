---
type: Architecture
title: Core and feature bundles
description: The small core, the feature bundles with their requirement IDs, the dependency graph and the build order.
tags: [architecture, bundles, core, dependencies]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }
---

# Rules

* **[E]** Small core, large feature bundles, explicit dependencies (owner,
  2026-12-08).
* **[V]** A bundle is one crate under `crates/bundles/<name>`: a Laravel for
  Rust package with one service provider that registers its routes,
  migrations, views, commands and events. It depends on `core` and on the
  bundles listed below, nothing else; Cargo enforces it, a CI check compares
  `Cargo.toml` with this page.
* **[V]** The repository root is the Laravel for Rust application (skeleton
  laravel/rust, `[lib] name = "app"`, crate `laravel-rust` 0.2.0, as set up
  by the repository-setup PR); it only composes: a generated provider list in
  dependency order. `crates/core` (`ulb-core`) is framework-free: domain
  types, ports, the `Bundle` trait and the dependency resolution. The parts
  of the core table below that need the framework (sign-in, sessions, shell
  pages) live in the root application. Where the framework's structure conflicts with this, see
  "Fit with core and bundles" in [Rust stack](/architecture/stack.md).
* **[V]** No cycles. A bundle that needs data of a later bundle reads it
  through a port trait in `core` that the later bundle implements.
* **[V]** Every bundle outside the core has an on/off switch per instance
  and per space (G7 of [Conflicts](/requirements/conflicts.md)).
* **[V]** Every bundle stands on its own except for its hard dependencies;
  a switched-off dependency switches its dependents off, and integrations
  are optional uses: [bundle dependencies](/architecture/bundle-dependencies.md) (#268).

# Core

Always on, no switch. Only what at least two bundles need. The DocType
engine is deliberately not in the core (D1 of
[DocType engine](/architecture/doctypes.md)).
Acceptance of the bundle and its abuse potential:
[bundle core](/architecture/core.md).

| Part | Requirements | Content |
|---|---|---|
| identity | GRD-15, RCH-03, TKT-11 | OIDC sign-in port, sessions, local accounts |
| organisation | STR-02, GRD-10, ORG-01 | directorate (Direktion), divisions (Dezernate), staff units (Stabsreferate), departments, teams; institutes with their own users, central and decentral editing (ORG-01, owner 16:40) |
| roles | RCH-01, ANF-04, FLV-11, KAD-07, AUT-09, ORG-01 | roles defined at run time, assignment scoped to an organisation unit [V], permission checks |
| spaces | BRD-05, CHT-08 | spaces (Räume) as the container of board, wiki, files, chat |
| references | WI-03, UX-05 | typed IDs (`WI-405`), badge resolver registry, links between any artifacts |
| events | WI-04 | append-only event log per artifact (history, audit, metrics source) |
| registry | S9 | feature switches, HTTP routes, MCP tools, views, jobs registered by bundles |
| outbox | TKT-06, KAD-08 | notifications and side effects as jobs |
| shell | UX-01..06, WI-02, CHT-02 | layout, German texts, light/dark switch, left navigation, chat column slot |

# Feature bundles

| # | Bundle | Requirements | Depends on | Replaces |
|---|---|---|---|---|
| 1 | gitlab-sync | GRD-01, 03, 07, 08, 09, 10, ANF-02, ANF-09 | core | - |
| 2 | work-items | WI-01..11 | gitlab-sync | Jira |
| 3 | board | BRD-01..04, BRD-06, KAP-03 (WIP), BRF-01..07 ([flexible boards](/requirements/flexible-boards.md)) | work-items | Jira, Businessmap |
| 4 | chat | CHT-01..05 | core | Mattermost |
| 5 | files | CHT-07, GRD-04 | core | - (Nextcloud port) |
| 6 | wiki | CHT-06, CHT-08, GRD-04 | gitlab-sync, files | Confluence |
| 7 | approvals | ANF-04, 05, 06, 08 | workflows | - |
| 8 | requirements | ANF-01, 02, 03, 07, 11 | work-items, approvals | Jira/Confluence |
| 9 | penpot-link | ANF-10 | requirements | - |
| 10 | mail-gateway | TKT-11, KAD-08, S3 | core | - |
| 11 | sla-workflows | TKT-06, 07, 08 | approvals, workflows | OTRS |
| 12 | tickets | TKT-01..05, 09, 10, 12, BRD-06 | work-items, mail-gateway, sla-workflows | OTRS, Jira SM |
| 13 | stakeholder-portal | STK-01..05, ANF-11 | requirements, tickets | - |
| 14 | automation | AUT-01, 02, 04..12, INT-06 (flow designer like n8n) | approvals, gitlab-sync, workflows | - |
| 15 | ai-agent | AUT-03, TKT-10, KAD-09 (hints), GRD-14 (in-app) | automation, tickets | - |
| 16 | capacity | KAP-01..07, SVC-07 | work-items, personnel | SAP (capacity) |
| 17 | service-catalog | SVC-01..11 | board, approvals, capacity | Confluence template |
| 18 | strategy-okr | STR-01, 03..10 | work-items, approvals | OpenProject (manual) |
| 19 | flight-levels | FLV-01..12 | strategy-okr, board | - |
| 20 | cadences-calendar | KAD-01..10, CRM-10, SVC-05 | chat, mail-gateway, capacity | - |
| 21 | metrics-reports | KPI-01..05 | gitlab-sync, approvals | - |
| 22 | customer-relations | CRM-01..09 | service-catalog, tickets, files | - |
| 23 | doctype-engine | ERP-01, ERP-07 | workflows | ERPNext/Frappe DocTypes |
| 24 | personnel | ERP-02, KAP-02 (absences) | doctype-engine | SAP HR |
| 25 | skills | ERP-04 | personnel | SAP / ERPNext skill map |
| 26 | training | ERP-03 | personnel, skills, approvals | SAP / ERPNext training |
| 27 | facilities | ERP-05 | doctype-engine | - (scope open, C14) |
| 28 | telephony | ERP-06 | facilities | - (phone directory, Q10) |
| 29 | workflows | WF-01 | core | Jira workflows |
| 30 | integrations | INT-01, INT-04 | workflows | - (webhooks, API tokens) |
| 31 | software-catalog | CAT-01..05 ([software catalog](/requirements/software-catalog.md)) | gitlab-sync | Backstage (catalog, TechDocs) |
| 32 | bi-platform | BI-01..06 ([BI platform](/requirements/bi-platform.md)) | software-catalog | Superset, Airflow, pg_ducklake (run beside it) |

Bundles personnel, skills, training and capacity run only in the shielded
V3 zone; see [Zones](/architecture/zones.md). Their dependencies on N
bundles are reads through N's API, not crate dependencies inside one build.

Bundle 31 comes from the owner's message of 2026-12-11 15:37 UTC
([software catalog](/architecture/software-catalog.md)).

Bundle 32 comes from the owner's message of 2026-12-13 17:40 UTC
([BI platform](/architecture/bi-platform.md)).

Bundles 29 and 30 come from the owner's message of 17:03 UTC
([Integration and document workflows](/architecture/integration-workflows.md)).
The REST API and the MCP endpoint are core (registry); every bundle exposes
its commands through both.

Bundles 23 to 28 come from the owner's message of 2026-12-08 16:37 UTC
([ERP scope](/requirements/erp-scope.md)); the engine is described in
[DocType engine](/architecture/doctypes.md). Whether further bundles (customer-relations,
service-catalog, capacity) also store their data as DocTypes is Q8.

The MCP server (GRD-14) is not a bundle: core owns the MCP endpoint, every
bundle registers its tools. The AI driver package for Playwright is a dev
tool outside the product ([Rust stack](/architecture/stack.md)).

# Dependency graph

```mermaid
graph TD
  core --> gitlab[gitlab-sync]
  core --> chat
  core --> files
  core --> wf[workflows]
  wf --> approvals
  wf --> sla
  wf --> dte
  wf --> integ[integrations]
  wf --> auto
  core --> mail[mail-gateway]
  gitlab --> wi[work-items]
  wi --> board
  gitlab --> wiki
  gitlab --> swc[software-catalog]
  swc --> bi[bi-platform]
  files --> wiki
  wi --> req[requirements]
  approvals --> req
  req --> penpot[penpot-link]
  approvals --> sla[sla-workflows]
  wi --> tickets
  mail --> tickets
  sla --> tickets
  req --> portal[stakeholder-portal]
  tickets --> portal
  approvals --> auto[automation]
  gitlab --> auto
  auto --> ai[ai-agent]
  tickets --> ai
  wi --> cap[capacity]
  dte[doctype-engine]
  dte --> pers[personnel]
  pers --> cap
  pers --> skills
  pers --> train[training]
  skills --> train
  approvals --> train
  dte --> fac[facilities]
  fac --> tel[telephony]
  board --> svc[service-catalog]
  approvals --> svc
  cap --> svc
  wi --> okr[strategy-okr]
  approvals --> okr
  okr --> flv[flight-levels]
  board --> flv
  chat --> kad[cadences-calendar]
  mail --> kad
  cap --> kad
  gitlab --> kpi[metrics-reports]
  approvals --> kpi
  svc --> crm[customer-relations]
  tickets --> crm
  files --> crm
```

# Build order **[V]**

Topological, the first slice delivers one usable flow per replaced tool:

1. core, gitlab-sync, work-items, board (Jira core flow)
2. chat, files, wiki, software-catalog, bi-platform (Confluence core flow; documentation from repositories; BI on the class of the catalog's services)
3. workflows, mail-gateway, approvals, sla-workflows, tickets (OTRS / ticket flow)
4. doctype-engine, personnel, capacity, skills, training, facilities, telephony (the "SAP" part; training needs approvals of step 3)
5. requirements, stakeholder-portal, penpot-link (requirements management)
6. automation, ai-agent, integrations (automation, AI, API/n8n/webhooks)
7. service-catalog, customer-relations, strategy-okr, flight-levels, cadences-calendar, metrics-reports (the rest)

Telephony lives in zone N: numbers hang on accounts of the core and on
rooms, not on personnel files (V3), so it does not depend on personnel.

Format: one line per step, `N. key, key, ... (comment)`; `cargo xtask queue`
parses this list and the table "Feature bundles". Steps 2 and 3 have no
dependency between them and can run in parallel after step 1; step 4 can
start with doctype-engine and personnel in parallel too.
