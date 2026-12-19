---
type: Requirement
title: "KNW-01 Wissensartikel aus Tickets und Self-Service"
description: "Requirement KNW-01 (tickets), conversation 2026-12-17: a ticket's solution becomes a knowledge article; articles serve self-service in the portal."
tags: [requirements, knw, knowledge, tickets, self-service]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 687
x-ulb-origin: conversation
x-ulb-system: tickets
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

# KNW-01 Wissensartikel aus Tickets und Self-Service

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Service-Team **möchte ich** aus der Lösung eines Tickets mit einem Klick einen Wissensartikel machen, der Stakeholdern im Portal vor einer neuen Anfrage angeboten wird, **damit** wiederkehrende Fragen ohne Ticket beantwortet werden.

## Criteria

- **KNW-01.1** From a solved ticket, "als Artikel festhalten" opens a draft article with question and solution, without personal data of the requester
- **KNW-01.2** An article belongs to a service, has an audience (Team, ULB) and a review date; it lives as a page of the service's domain bundle (wiki, DOC-06)
- **KNW-01.3** While a person writes a request in the portal, matching articles of the chosen service are shown; "hat geholfen" is counted
- **KNW-01.4** Ticket handling suggests matching articles and known errors (SLC-03) to the agent
- **KNW-01.5** Articles past their review date appear in documentation health (DOC-07)

## Decisions

* **[V]** Knowledge-centred service: articles grow from real tickets, not from a separate writing project.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
