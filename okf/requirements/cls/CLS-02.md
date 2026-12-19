---
type: Requirement
title: "CLS-02 Vertraulichkeitsklasse je Artefakt im ERP"
description: "Requirement CLS-02 (core), conversation 2026-12-17: requirements, tickets, wiki pages and articles carry their own class, default from the service, only raised."
tags: [requirements, cls, confidentiality, artefacts]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 707
x-ulb-origin: conversation
x-ulb-system: core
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

# CLS-02 Vertraulichkeitsklasse je Artefakt im ERP

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> wichtig hierbei ist, dass code vertraulichkeitsklasse v1 haben kann, aber die daten die man bei den anforderungen erwähnt v3. dieses außeinanderdröseln ist wichtig, ob mir ein ki agent helfen darf oder nciht. bei v1 im code ja in gitlab repo, aber eben in erp nicht etc.

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Product Owner **möchte ich**, dass jedes Artefakt im ERP (Anforderung, Ticket, Wiki-Seite, Wissensartikel) seine eigene Klasse hat, **damit** eine Anforderung, die V3-Daten nur beschreibt, nicht automatisch V3 ist, eine mit echten V3-Daten aber schon.

## Criteria

- **CLS-02.1** Requirements, tickets, wiki pages, knowledge articles and chat spaces have a class field; the default is the docs class of their service (CLS-01), or V2 without service
- **CLS-02.2** The class can be raised by anyone who may edit; lowering below the default needs the four-eyes approval and a reason
- **CLS-02.3** On save a deterministic check looks for personal data patterns (names from the directory, matriculation numbers, mail addresses, birth dates, IBAN); a hit proposes raising to V3, a person decides
- **CLS-02.4** Reading, search, palette, MCP and exports respect the artefact class like the data access rules (#366 ff.); a hidden artefact answers like a missing one
- **CLS-02.5** The class is shown as a badge on every artefact and in lists

## Decisions

* **[E]** Owner 2026-12-17 12:57 UTC: code may be V1 while data mentioned in requirements is V3; separating this decides whether an AI agent may help.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
