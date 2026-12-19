---
type: Requirement
title: "KNW-08 Ansprechpartner je Thema"
description: "Requirement KNW-08 (service-catalog), conversation 2026-12-17: who to ask about a topic, derived from service ownership and decisions, by team."
tags: [requirements, knw, knowledge, ownership]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 694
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

# KNW-08 Ansprechpartner je Thema

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Mitarbeitende **möchte ich** zu einem Thema herausfinden, welches Team zuständig ist, **damit** Fragen schnell beim richtigen Team landen.

## Criteria

- **KNW-08.1** Search for a topic lists the teams that own services (GRD-11), components and glossary terms (KNW-05) matching it, and the teams named in decisions on it
- **KNW-08.2** Answers name teams and their internal contacts (CRM-07), never skills or personal data

## Decisions

* **[V]** Derived from ownership, not from the skills bundle (V3 zone).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
