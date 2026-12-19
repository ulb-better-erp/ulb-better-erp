---
type: Requirement
title: "KNW-06 Gremien und Beschlüsse"
description: "Requirement KNW-06 (wiki), conversation 2026-12-17: committees, meetings and resolutions, linked to the services and requirements they affect."
tags: [requirements, knw, knowledge, decisions, committees]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 692
x-ulb-origin: conversation
x-ulb-system: wiki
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

# KNW-06 Gremien und Beschlüsse

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Abteilungsleitung **möchte ich** Gremien, Sitzungen und Beschlüsse festhalten und mit den betroffenen Diensten und Anforderungen verknüpfen, **damit** nachvollziehbar ist, worauf eine Entscheidung beruht.

## Criteria

- **KNW-06.1** A committee has members as roles or teams, a cadence (KAD) and a space
- **KNW-06.2** A resolution has date, text, committee and links to services, requirements and objectives; it is an OKF page of type Decision in the domain bundle
- **KNW-06.3** Technical decisions (DOC-02) and requirements may name a resolution as source; the resolution shows them in return (DOC-06.3)

## Decisions

* **[V]** Minutes of the meeting stay with the meeting (KAD); only resolutions become decision pages.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
