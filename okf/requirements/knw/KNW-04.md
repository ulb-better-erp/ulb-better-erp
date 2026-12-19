---
type: Requirement
title: "KNW-04 Zufriedenheit als Kennzahl"
description: "Requirement KNW-04 (metrics-reports), conversation 2026-12-17: short feedback after tickets and a yearly survey per service, as service metrics."
tags: [requirements, knw, stakeholder, satisfaction, kpi]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 690
x-ulb-origin: conversation
x-ulb-system: metrics-reports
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

# KNW-04 Zufriedenheit als Kennzahl

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Abteilungsleitung **möchte ich** die Zufriedenheit mit jedem Dienst messen, kurz nach Tickets und jährlich im Überblick, **damit** Reviews auf Rückmeldungen statt auf Vermutungen beruhen.

## Criteria

- **KNW-04.1** After a ticket closes, the requester may answer one question (1 to 5) and a free text, once, in the portal or by a link in the closing mail
- **KNW-04.2** A yearly survey per service with a few fixed questions goes to its users (CRM-08); answers are anonymous, results of fewer than 5 answers are not shown
- **KNW-04.3** Both feed a satisfaction metric per service (KPI-01), shown to the roles of KPI-02 and in the service review (SLC-07)

## Decisions

* **[V]** No ranking of persons or teams by satisfaction; the metric is per service.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
