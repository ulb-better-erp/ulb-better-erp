---
type: Requirement
title: "KNW-02 Kommunikationsplan je Dienst"
description: "Requirement KNW-02 (customer-relations), conversation 2026-12-17: per service, who is told about changes, outages, releases and retirement, derived from CRM and RACI."
tags: [requirements, knw, stakeholder, communication, raci]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 688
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

# KNW-02 Kommunikationsplan je Dienst

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Dienstverantwortung **möchte ich** je Dienst festlegen, wer bei Change, Störung, Release und Stilllegung informiert wird, ohne Listen doppelt zu pflegen, **damit** die Richtigen Bescheid wissen.

## Criteria

- **KNW-02.1** The plan has one row per event kind (change, maintenance, outage, release, retirement, review result) with the audiences and the channel (portal, mail, chat space)
- **KNW-02.2** Audiences are derived: users of the service (CRM-08), stakeholders by relation type (CRM-09), the RACI parts (ANF-06), subscribers (SLC-04); nobody is typed in twice
- **KNW-02.3** SLC-02, SLC-04, SLC-05 and SLC-08 send through the plan; a service without plan uses a default per event kind
- **KNW-02.4** The plan page shows who would be reached for each event, before anything is sent

## Decisions

* **[V]** Part of customer-relations, which already holds organisations, contacts and relation types.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
