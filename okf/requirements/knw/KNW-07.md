---
type: Requirement
title: "KNW-07 Partner, Verbünde und Förderprojekte"
description: "Requirement KNW-07 (customer-relations), conversation 2026-12-17: external partners, consortia and funded projects with term, linked to services."
tags: [requirements, knw, stakeholder, partners, funding]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 693
x-ulb-origin: conversation
x-ulb-system: customer-relations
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

# KNW-07 Partner, Verbünde und Förderprojekte

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Abteilung **möchte ich** externe Partner, Verbünde und Förderprojekte mit Laufzeit am Dienst sehen, **damit** klar ist, wovon ein Dienst abhängt und wann eine Förderung endet.

## Criteria

- **KNW-07.1** Partner and consortium are organisations of customer-relations with their relation type
- **KNW-07.2** A funded project has funder, term, services and objectives; its end date reminds the owning team like a contract (SLC-06)
- **KNW-07.3** The service page lists partners and projects; the lifecycle overview shows services whose funding ends within 12 months

## Decisions

* **[E]** No amounts (GRD-12).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
