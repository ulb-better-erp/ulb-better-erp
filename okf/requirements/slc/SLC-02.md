---
type: Requirement
title: "SLC-02 Leichtgewichtiges Change Management"
description: "Requirement SLC-02 (work-items), conversation 2026-12-17: changes as work items with risk, approval, calendar and collision warning."
tags: [requirements, slc, service, change, calendar]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 680
x-ulb-origin: conversation
x-ulb-system: work-items
x-ulb-aspects: open
sources:
  - id: owner-sm
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:13 UTC
    title: "was ist für service management noch wichtig? ..."
  - id: owner-go
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:16 UTC
    title: "ja pack sie mit ein. schaue nach lücken, widersprüchen etc. ..."
  - id: concept
    resource: https://claude.ai/artifact/49tPZEMBYZG835V3gAa9F9
    title: "Konzept Docs as Code und Service-Lebenszyklus (Claude Doc, 2026-12-17)"
---

# SLC-02 Leichtgewichtiges Change Management

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Team **möchte ich** Änderungen an einem Dienst als Change mit Risiko, Freigabe und Termin planen und einen Change-Kalender mit Wartungsfenstern sehen, **damit** Änderungen abgestimmt und ohne Überraschung für Nutzende laufen.

## Criteria

- **SLC-02.1** A change is a work item of type change at one service (SLC-01) with risk (gering, mittel, hoch), planned window, rollback note and affected services
- **SLC-02.2** Standard changes (a template marked low risk) need no approval; medium and high risk need an approval of type change (approvals) before the window, high risk by two persons
- **SLC-02.3** A change calendar shows planned changes and maintenance windows of all services; a change outside the service's maintenance window needs a reason
- **SLC-02.4** Two changes in overlapping windows on services that depend on each other (dependency graph #341) get a warning on both
- **SLC-02.5** Starting and finishing a change notifies by the communication plan (KNW-02) and, for downtime, the status page (SLC-04)
- **SLC-02.6** Because a change is a work item, teams can work it in GitLab alone (GRD-08)

## Decisions

* **[V]** No change advisory board as a role of its own; the approval of the risk level is the board. A recurring change meeting can be a cadence (KAD).
* **[V]** A release (SLC-05) may close changes; the change stays the unit of approval.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
