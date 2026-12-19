---
type: Requirement
title: "SLC-03 Problem Management und bekannte Fehler"
description: "Requirement SLC-03 (tickets), conversation 2026-12-17: tickets bundled into problems with cause, workaround, known error and a post-incident report."
tags: [requirements, slc, service, problem, incident, knowledge]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 681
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

# SLC-03 Problem Management und bekannte Fehler

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Service-Team **möchte ich** wiederkehrende Störungen als Problem bündeln, Ursache und Workaround festhalten und nach großen Störungen einen Nachbericht bekommen, **damit** Fehler nicht wiederkehren und Wissen erhalten bleibt.

## Criteria

- **SLC-03.1** A problem belongs to one service and links any number of tickets; a ticket can be added to an open problem from the ticket
- **SLC-03.2** A problem records cause, workaround and state (offen, Ursache bekannt, behoben); with a workaround it becomes a known error that ticket handling suggests on matching new tickets
- **SLC-03.3** A known error is published as a knowledge article (KNW-01) under the service's visibility
- **SLC-03.4** After an emergency ticket (TKT-12) or a problem marked major, the agent (DOC-02) drafts a post-incident report: timeline from ticket events, cause, measures; it lands as an OKF page in the service's repository by merge request
- **SLC-03.5** Measures of a problem become work items or changes (SLC-02) linked to it; the problem closes when they are done

## Decisions

* **[V]** Problems are part of the tickets bundle, not a bundle of their own: they reuse its search, rights and SLA data.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
