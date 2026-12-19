---
type: Requirement
title: "SLC-01 Durchgängiger Lebenszyklus am Dienst"
description: "Requirement SLC-01 (service-catalog), conversation 2026-12-17: one service page carries the whole lifecycle; every lifecycle record links to its service."
tags: [requirements, slc, service, lifecycle, fitsm]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 679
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

# SLC-01 Durchgängiger Lebenszyklus am Dienst

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Dienstverantwortung **möchte ich** auf einer Seite je Dienst den ganzen Lebenszyklus sehen, von der Idee über Betrieb bis zur Stilllegung, mit allem, was im Betrieb dazu entsteht, **damit** der Lebenszyklus ohne Lücken an einem Ort liegt.

## Criteria

- **SLC-01.1** The service page shows the engineering phase (SVC-01) and, from phase 5 on, the operating practices: changes, problems, releases, status and maintenance, contracts, reviews, retirement
- **SLC-01.2** Every record of SLC-02 to SLC-08 and KNW-01 names exactly one service of the core data set (by its ID); a record without service is refused
- **SLC-01.3** Which practices are offered follows the phase: before phase 5 only planned releases and changes of the implementation, from phase 5 all, after "Außer Betrieb" read only
- **SLC-01.4** A lifecycle overview lists all internal services with phase, retirement status, open changes, open problems and the date of the next review
- **SLC-01.5** The practices follow FitSM as a lightweight frame; the page names the FitSM process of each practice
- **SLC-01.6** Roles and stakeholder tasks per phase follow SLC-09; the class of every record follows CLS-01 and CLS-02

## Decisions

* **[V]** FitSM as the frame (lightweight, free, made for research institutions); the five HSE phases stay the engineering part (SVC-01), FitSM's operating processes hang off phase 5.
* **[V]** Only internal services of the ULB (SVC-09, SVC-10); the ServiceManager keeps external services.
* **[E]** No costs (GRD-12) and no asset management (GRD-13): the FitSM parts on budgeting and on configuration items other than software and services are left out.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
