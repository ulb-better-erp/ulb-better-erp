---
type: Architecture
title: Docs as code and the service lifecycle
description: Concept of 2026-12-17 - domain bundle in the wiki, technical bundle in each repository, one lifecycle per service (five phases, FitSM in operation, retirement), class groups and the AI rule; requirements DOC, SLC, KNW, CLS.
tags: [architecture, concept, docs-as-code, service-lifecycle, confidentiality, ai]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-17T15:00:00Z }
sources:
  - id: concept
    resource: https://claude.ai/artifact/YHx3Sgh2a92Jv8RD5WZePv
    title: "Kurzkonzept Docs as Code und Service-Lebenszyklus (Claude Doc, 2026-12-17), long version https://claude.ai/artifact/49tPZEMBYZG835V3gAa9F9"
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:00 to 14:46 UTC
    title: "Owner conversation; 14:46 UTC: build the concept carefully into the platform, Jira- and Confluence-like, with requirements management and issues"
  - id: handbook
    resource: Handbuch Service Engineering der ULB, chapters 2, 8 and 9
    title: Five-phase model, decision points, roles, literature (Meiren/Barth 2002, Rittel/Webber 1974, Dinger/Schutzeichel 2025)
---

# Summary

The concept was worked out with the owner on 2026-12-17[^owner] and is kept
as a short document with pictures[^concept]. This page holds what a builder
needs: the principles, the lifecycle, the class rule and where each
requirement goes. The requirement files hold the criteria.

# Release

**[E]** The concept is the central idea of the platform and part of
release 1 (owner, 2026-12-17 18:02 UTC); its rows are on
[acceptance of the service lifecycle](/requirements/acceptance-service-lifecycle.md).

# Principles

* **[E]** Every GitLab project keeps an OKF bundle; an agent maintains it
  from decisions and discussions ([DOC-01](/requirements/doc/DOC-01.md),
  [DOC-02](/requirements/doc/DOC-02.md)).
* **[E]** The wiki is where requirements and service engineering live, the
  repository bundle holds technical decisions and conclusions; AI must pick
  up both ([DOC-06](/requirements/doc/DOC-06.md)).
* **[V]** The repository is the source of what it holds; the platform
  writes only merge requests (CAT-03), except a new project from the
  template ([DOC-08](/requirements/doc/DOC-08.md)).
* **[V]** Stable IDs link wiki and repository; the platform derives reverse
  links. The service is the hinge: team space, service, catalog system,
  repositories.
* **[V]** One index over wiki and bundle pages, read by people and AI
  through the same rights; no copies across class borders.

# Lifecycle

**[V]** The five phases of the handbook (SVC-01) stay the engineering
part[^handbook]; FitSM practices hang off phase 5; retirement is a process on
the existing statuses "Abgekündigt" and "Außer Betrieb", not a sixth phase.

| Segment | Phases | New requirements |
|---|---|---|
| Service Creation | 1 Idee | [SLC-09](/requirements/slc/SLC-09.md) (ideas from the portal, roles) |
| Service Engineering | 2 Konkretisieren, 3 Konzipieren | SLC-09, [SLC-06](/requirements/slc/SLC-06.md) contracts, [KNW-07](/requirements/knw/KNW-07.md) partners |
| Service Management | 4 Implementieren, 5 Betreiben | [SLC-02](/requirements/slc/SLC-02.md) change, [SLC-03](/requirements/slc/SLC-03.md) problem, [SLC-04](/requirements/slc/SLC-04.md) status, [SLC-05](/requirements/slc/SLC-05.md) releases, [SLC-07](/requirements/slc/SLC-07.md) review |
| End | retirement | [SLC-08](/requirements/slc/SLC-08.md) |
| Across | knowledge, stakeholders | KNW-01 to KNW-09, DOC-01 to DOC-09 |

[SLC-01](/requirements/slc/SLC-01.md) puts it on one page per service. The
decision in operation is fortsetzen, anpassen, pausieren or beenden, as in
the handbook.

# Classes and AI

* **[E]** Classes are kept apart per group: data, code, KPIs, docs
  ([CLS-01](/requirements/cls/CLS-01.md)), and every ERP artefact has its own
  class ([CLS-02](/requirements/cls/CLS-02.md)). A requirement that
  describes V3 data is not V3 itself; one that contains V3 data is.
* **[V]** Rule ([CLS-03](/requirements/cls/CLS-03.md)): the highest class in
  an AI context is at most the clearance of the model (connection
  `llm-<name>`, #369), and the person may read every artefact. MCP clients
  carry their model's clearance; outputs inherit the highest input class.
* **[V]** Class changes decided in the ERP are mirrored into repositories by
  merge request ([DOC-04](/requirements/doc/DOC-04.md)).

# Earlier decisions kept

| Decision | Effect |
|---|---|
| GRD-12 no costs | no cost per service, contracts and funding without amounts |
| GRD-13 no asset management | licences are contracts, an SBOM lists software components |
| SVC-09, SVC-10 internal services, ULB only | status page and portal only signed in, only internal services |
| GRD-07, GRD-08 GitLab as second view | changes are work items, workable in GitLab |
| GRD-04 wiki for documentation | Confluence-like functions in the wiki bundle ([KNW-09](/requirements/knw/KNW-09.md)) |

# Where it is built

| Bundle | Requirements |
|---|---|
| software-catalog | DOC-01, DOC-03, DOC-04, SLC-05, CLS-01 |
| wiki | DOC-06, DOC-09, KNW-05, KNW-06, KNW-09 |
| ai-agent | DOC-02, CLS-03, the knowledge index of DOC-06.4 |
| service-catalog | SLC-01, SLC-06 to SLC-09, KNW-08 |
| work-items | SLC-02 |
| tickets | SLC-03, KNW-01 |
| stakeholder-portal | SLC-04 |
| customer-relations | KNW-02, KNW-03, KNW-07 |
| metrics-reports | KNW-04, DOC-07 |
| bi-platform | DOC-05 |
| gitlab-sync | DOC-08 |
| core | CLS-02 |

# Build order [V]

2026-12-20, under the owner's delegation to decide and go on: the
requirements are built in the order of the umbrella issue #711 (1
foundation, 2 classes in the repository, 3 operation, 4 knowledge, 5
steering, 6 agent and reports, later), one requirement issue per slice,
each split into one criterion per aspect on
[acceptance](/requirements/acceptance-service-lifecycle.md) before its code.
Classes come first because every later record carries one (SLC-01.6):
CLS-01, then CLS-02, then SLC-01 and SLC-09, then CLS-03 with the AI
connections. A criterion that belongs to a requirement built later (the
class report of DOC-05, the mirror of DOC-04) stays with that requirement.

**[U]** Before DOC-02 is built: whether an agent that summarises
discussions needs the staff council's consent.
