---
type: Requirement
title: "SLC-09 Rollen und Stakeholder-Beteiligung je Phase"
description: "Requirement SLC-09 (service-catalog), conversation 2026-12-17: product owner, project management, stakeholders and experts get their tasks per phase; the platform says what is missing."
tags: [requirements, slc, service, roles, stakeholder, project]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 709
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

# SLC-09 Rollen und Stakeholder-Beteiligung je Phase

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> das klingt genau nach unserem service engineering prozess, was einen service von der idee hin zum service begleitet und immer weitere informationen zusammenbringt und die entsprechenden stakeholder abfragt / managed. sehr gerne ist dieser ablauf also auch für stakeholder und projektmanager zu nutzen, mithilfe dessen dann dienste aufgebaut werden. [...]

> baue das konzept sorgfältig in das bestehende system ein. gerne änderst du auch bestheende anforderungen und formulare, um es zu integrieren. mir ist das besonders wichtig, dass das konzept untestützt wird, mit jira und confluence ähnlichen funktionalitäten. [...]

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Product Owner, Projektmanagement oder Stakeholder **möchte ich** in jeder Phase sehen, was meine Aufgabe ist und was für den nächsten Entscheidungspunkt fehlt, **damit** wir Dienste gemeinsam nach dem Service-Engineering-Prozess aufbauen.

## Criteria

- **SLC-09.1** A service draft names product owner (required from phase 1), project lead and the expert group of each decision point
- **SLC-09.2** Ideas can be submitted through the stakeholder portal and become a draft in phase 1 with the submitter as stakeholder; a duplicate hint lists catalog services with similar names
- **SLC-09.3** From phase 2 the draft links one project (work items space or board); the project shows the draft's phase and the draft shows the project's progress
- **SLC-09.4** The draft page lists per phase what is missing for the next decision point (mandatory fields, user stories, prototype, arc42, class fields, contracts) and who is to deliver it
- **SLC-09.5** The product owner can ask stakeholders for feedback on a draft; the request appears in the portal with a deadline and answers are stored on the draft
- **SLC-09.6** A decision point meeting with the expert group is scheduled through cadences-calendar; its result is the approval of SVC-04
- **SLC-09.7** The phases are grouped as in the handbook: Service Creation (1), Service Engineering (2, 3), Service Management (4, 5)

## Decisions

* **[V]** Roles as in the handbook of service engineering (product owner, expert group, decision makers); project management stays in work items and board (GRD-07).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
