---
type: Requirement
title: "SLC-07 Service-Review und Verbesserungsregister"
description: "Requirement SLC-07 (service-catalog), conversation 2026-12-17: a yearly review per service with metrics and feedback; an improvement register."
tags: [requirements, slc, service, review, improvement]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 685
x-ulb-origin: conversation
x-ulb-system: service-catalog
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

# SLC-07 Service-Review und Verbesserungsregister

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Abteilungsleitung **möchte ich** jeden Dienst regelmäßig mit Kennzahlen, Rückmeldungen und offenen Problemen überprüfen und Verbesserungen festhalten, **damit** Dienste besser werden statt nur zu laufen.

## Criteria

- **SLC-07.1** Each operated service has a review interval (default yearly) and a review appointment through cadences-calendar
- **SLC-07.2** The review page is prepared automatically: SLA fulfilment, availability, tickets and problems, satisfaction (KNW-04), changes, contracts ending, documentation health (DOC-07), open points of the OKF bundle
- **SLC-07.3** The review records the decision (fortsetzen, anpassen, pausieren, beenden; as the handbook's decision point in operation) as an approval; "pausieren" sets the service status to paused with a reason and a date to look again, "beenden" starts the retirement (SLC-08)
- **SLC-07.4** Improvements from reviews, problems and feedback go into one register per service with state and owner team; each can become a work item
- **SLC-07.5** The review result is written into the service's domain bundle (DOC-06) and summarised in the check-in report of strategy (STR-08) where it touches an objective

## Decisions

* **[V]** Metrics in the review are visible to the roles of SVC-11 and KPI-02 only.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
