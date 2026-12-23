---
type: Requirement
title: "DOC-08 Projektvorlage für neue Dienste"
description: "Requirement DOC-08 (gitlab-sync), conversation 2026-12-17: a new GitLab project starts with catalog file, OKF skeleton and CI include."
tags: [requirements, doc, okf, gitlab, template]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 696
x-ulb-origin: conversation
x-ulb-system: gitlab-sync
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

# DOC-08 Projektvorlage für neue Dienste

The owner's words ([owner-go]), on the ideas of the concept ([concept]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Team **möchte ich** ein neues Projekt aus der Plattform anlegen, das schon Katalogdatei, OKF-Gerüst und Prüf-CI mitbringt, **damit** jeder Dienst von Anfang an sauber dokumentiert ist.

## Criteria

- **DOC-08.1** From a service draft in phase 4 (or from the team page) the platform creates a GitLab project in the team's group with catalog-info.yaml (owner, system, classes), okf/ skeleton and the CI include of DOC-01.3
- **DOC-08.2** The template lives in a repository of the department and is versioned; the platform only fills placeholders
- **DOC-08.3** Creating a project needs gitlab_sync.manage on the team and is audited

## Decisions

* **[V]** The only write that is not a merge request: a new empty project from the template.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
