---
type: Requirement
title: "SLC-05 Releases und Umgebungen am Dienst"
description: "Requirement SLC-05 (software-catalog), conversation 2026-12-17: GitLab releases and environments per service, release notes to stakeholders."
tags: [requirements, slc, service, release, environment, gitlab]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 683
x-ulb-origin: conversation
x-ulb-system: software-catalog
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

# SLC-05 Releases und Umgebungen am Dienst

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Stakeholder **möchte ich** sehen, welche Version eines Dienstes auf welcher Umgebung läuft und was neu ist, **damit** ich weiß, wo ich eine Anforderung prüfen kann.

## Criteria

- **SLC-05.1** The service page lists releases of the linked repositories (GitLab releases and tags) and the environments with the deployed version (GitLab environments)
- **SLC-05.2** A requirement or work item shows on which environment it is deployed, for the stakeholder view (STK-01)
- **SLC-05.3** Release notes come from the changelog fragments of a release; the stakeholders of the service (communication plan KNW-02) get them in the portal and, if subscribed, by mail
- **SLC-05.4** A release can name the changes (SLC-02) it delivers

## Decisions

* **[V]** GitLab is the source of releases and environments (GRD-01); the platform only reads them.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
