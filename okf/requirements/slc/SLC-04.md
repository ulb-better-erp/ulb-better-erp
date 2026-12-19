---
type: Requirement
title: "SLC-04 Statusseite, Wartung und Notfallplan je Dienst"
description: "Requirement SLC-04 (stakeholder-portal), conversation 2026-12-17: per-service status for signed-in ULB staff, maintenance and outages, subscriptions, continuity plan."
tags: [requirements, slc, service, availability, status, continuity]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 682
x-ulb-origin: conversation
x-ulb-system: stakeholder-portal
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

# SLC-04 Statusseite, Wartung und Notfallplan je Dienst

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Stakeholder **möchte ich** je Dienst sehen, ob er läuft, wann Wartung geplant ist und welche Störung gerade besteht, und das abonnieren können, **damit** ich nicht nachfragen muss.

## Criteria

- **SLC-04.1** Each operated service has a status: in Betrieb, eingeschränkt, gestört, Wartung; set by the service team or by an open emergency ticket (TKT-12)
- **SLC-04.2** A status page in the stakeholder portal lists the services the person may see (SVC-10: only ULB, nobody outside), with planned maintenance from SLC-02 and current outages with plain-language updates
- **SLC-04.3** A person can subscribe to a service; status changes and planned maintenance go out by mail through the mail gateway, at most one mail per hour and service unless the status gets worse
- **SLC-04.4** Each service has a continuity plan page (restart order, dependencies, contacts as teams, where backups live) reviewed in the service review (SLC-07)
- **SLC-04.5** Availability per month follows from the status history and is a service metric (KPI-01)

## Decisions

* **[V]** No public status page; the university intranet has its own interface (SVC-10).
* **[U]** Status set automatically from monitoring (Grafana, KPI-03) later; first by hand and by emergency tickets.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
