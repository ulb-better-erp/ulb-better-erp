---
type: Requirement
title: "DOC-07 Doku-Gesundheit und Frische-Erinnerung"
description: "Requirement DOC-07 (metrics-reports), conversation 2026-12-17: a health score per repository and team; stale pages create tasks for their owner."
tags: [requirements, doc, okf, documentation, kpi]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 695
x-ulb-origin: conversation
x-ulb-system: metrics-reports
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

# DOC-07 Doku-Gesundheit und Frische-Erinnerung

The owner's words ([owner-go]), on the ideas of the concept ([concept]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Team **möchte ich** sehen, wie gesund die Dokumentation meiner Dienste ist, und an veraltete Seiten erinnert werden, **damit** Doku nicht still veraltet.

## Criteria

- **DOC-07.1** Per repository: catalog file present and valid, OKF bundle valid, classes set, no page past stale_after, CI green on the default branch, SBOM present; each point pass or fail
- **DOC-07.2** Per team and service a share of passed points, as a metric and in the service review (SLC-07)
- **DOC-07.3** A page past stale_after (OKF bundle, wiki page, knowledge article) gives its owner team a task; confirming it sets a new verified date by merge request or wiki edit

## Decisions

* **[V]** The checks are the deterministic ones of DOC-01.3; no model judges quality.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
