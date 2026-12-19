---
type: Requirement
title: "KNW-09 Vorlagen und eingebettete Listen im Wiki"
description: "Requirement KNW-09 (wiki), conversation 2026-12-17: Confluence-like page templates (service documentation per phase) and live lists of work items, requirements and decisions in pages."
tags: [requirements, knw, wiki, templates, confluence]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 710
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

# KNW-09 Vorlagen und eingebettete Listen im Wiki

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> baue das konzept sorgfältig in das bestehende system ein. gerne änderst du auch bestheende anforderungen und formulare, um es zu integrieren. mir ist das besonders wichtig, dass das konzept untestützt wird, mit jira und confluence ähnlichen funktionalitäten. [...]

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Team **möchte ich** im Wiki Seitenvorlagen und eingebettete, aktuelle Listen von Work Items, Anforderungen und Entscheidungen nutzen, wie ich es aus Confluence mit Jira kenne, **damit** Fachdoku und Arbeit zusammenpassen.

## Criteria

- **KNW-09.1** Page templates per space and department, with OKF front matter; bundled: service documentation per phase (form template of the handbook), decision, meeting resolution, knowledge article, continuity plan
- **KNW-09.2** A page can embed a live list by a saved query: work items, requirements, decisions of the technical bundles, changes, problems; the list respects the reader's rights and classes
- **KNW-09.3** An ID in the text (e.g. ANF-12, SLC-03, a work item number) renders as a chip with title and status
- **KNW-09.4** Pages form a tree per space with breadcrumbs, versions and comments

## Decisions

* **[V]** Confluence-like functions are built into the wiki bundle (GitLab group wiki stays the store, GRD-04); macros are limited to these list kinds, no free scripting.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
