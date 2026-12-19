---
type: Requirement
title: "SLC-08 Stilllegung eines Dienstes"
description: "Requirement SLC-08 (service-catalog), conversation 2026-12-17: retiring a service with announcement, dependents check, data handling and a final decision."
tags: [requirements, slc, service, retirement, lifecycle]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 686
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

# SLC-08 Stilllegung eines Dienstes

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Dienstverantwortung **möchte ich** einen Dienst geordnet abkündigen und außer Betrieb nehmen, mit Information der Nutzenden und Prüfung der Abhängigen, **damit** am Ende kein Dienst still verschwindet und keine Daten liegen bleiben.

## Criteria

- **SLC-08.1** Announcing the end needs an approval of type SV with the planned end date; the data set status becomes "Abgekündigt" (existing retirement status)
- **SLC-08.2** Announcing lists the services that depend on it (dependency graph #341) and the users (CRM-08); each gets a notice by the communication plan (KNW-02)
- **SLC-08.3** A checklist per retirement: data archived or deleted per confidentiality class, contracts ended (SLC-06), repositories archived, documentation marked deprecated, status page entry removed
- **SLC-08.4** "Außer Betrieb" needs a second approval once the checklist is complete; then the service and its records are read only and stay findable

## Decisions

* **[V]** Retirement is a process on an operated service, not a sixth engineering phase: SVC-01 keeps its five phases, the data set already has the statuses "Abgekündigt" and "Außer Betrieb".

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
