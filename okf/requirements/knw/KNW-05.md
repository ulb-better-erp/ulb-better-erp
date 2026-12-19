---
type: Requirement
title: "KNW-05 Glossar"
description: "Requirement KNW-05 (wiki), conversation 2026-12-17: ULB terms defined once, linked in wiki, portal and AI answers."
tags: [requirements, knw, knowledge, glossary]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 691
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

# KNW-05 Glossar

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Mitarbeitende **möchte ich** ein Glossar der ULB-Begriffe, das in Wiki, Portal und KI-Antworten verlinkt ist, **damit** alle dieselben Wörter meinen.

## Criteria

- **KNW-05.1** A term has a name, synonyms, a definition, an owner team and related services
- **KNW-05.2** Wiki pages, portal texts and knowledge articles mark known terms with a link to the definition
- **KNW-05.3** The knowledge index (DOC-06.4) includes the glossary; AI answers use and link its definitions
- **KNW-05.4** The glossary is one OKF page per term in a department-wide domain bundle

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
