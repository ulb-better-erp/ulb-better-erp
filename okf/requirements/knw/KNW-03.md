---
type: Requirement
title: "KNW-03 Stakeholder-Landkarte"
description: "Requirement KNW-03 (customer-relations), conversation 2026-12-17: influence and interest per service as a 2x2 from CRM data."
tags: [requirements, knw, stakeholder, map]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 689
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

# KNW-03 Stakeholder-Landkarte

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Dienstverantwortung **möchte ich** die Stakeholder eines Dienstes nach Einfluss und Interesse sehen, **damit** ich weiß, wen ich wie einbinde.

## Criteria

- **KNW-03.1** Each stakeholder relation of a service gets influence and interest (niedrig, hoch)
- **KNW-03.2** The service page draws the four fields (eng einbinden, zufriedenstellen, informieren, beobachten) with the stakeholders as named dots
- **KNW-03.3** The field suggests the default audience in the communication plan (KNW-02)

## Decisions

* **[V]** Values are an assessment of organisations and roles, not of persons.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
