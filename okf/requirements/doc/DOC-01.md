---
type: Requirement
title: "DOC-01 OKF-Bündel in jedem GitLab-Projekt"
description: "Requirement DOC-01 (software-catalog) from a conversation of 2026-12-17: every GitLab project keeps an OKF bundle, checked in its CI and readable in the ERP."
tags: [requirements, doc, docs-as-code, okf, gitlab, catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 672
x-ulb-origin: conversation
x-ulb-system: software-catalog
x-ulb-aspects: open
sources:
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:00 UTC
    title: "lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte ..."
  - id: owner-wiki
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:04 UTC
    title: "beim konzept: wiki ist genau der punkt ..."
  - id: concept
    resource: https://claude.ai/artifact/49tPZEMBYZG835V3gAa9F9
    title: "Konzept Docs as Code mit der ULB-ERP-Plattform (Claude Doc, 2026-12-17)"
---

# DOC-01 OKF-Bündel in jedem GitLab-Projekt

The owner's words ([owner]):

> lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte? hast du eine empfehlung? ich würde gerne sehen, dass alle projekte in gitlab ein okf bundle vault pflegen, indem der agent dies automatisiert pflegt bei entscheidungen und diskussionen. was könnte man da als erp system von nutzen? zB backstage service katalog und abhängigkeiten wäre ja hier spannend mithilfe einer einfachen yaml sprache? und dann würde man sicher noch gerne im erp auf informationen zugreifen können aus den repositories. oder aber auch updates von vertraulichkeitsklassen automatisiert als MR in repos anlegen, um den technikern eine leichte arbeit zu ermöglichen mit KI und der verwaltung eine automatisierte informationsbeschaffung anhand dieser datenbereitstellung zu bieten. was gäbe es noch? ideen bau daraus ein konzept aus

This file covers the bundle itself; the agent is DOC-02, repository
information DOC-03, confidentiality classes DOC-04, reports DOC-05, the
wiki bridge DOC-06. Catalog and dependencies in YAML need no new
requirement: they are CAT-02 and the dependency graph (#341).

## Criteria

- **DOC-01.1** A project of a team linked to GitLab may hold an OKF v0.3
  bundle under `okf/` at its root; the ERP reads it like
  `catalog-info.yaml` (blob ids, only changed files cost a request) and
  links it to the project's catalog entities
- **DOC-01.2** The entity page shows the bundle: decisions, open points,
  the newest log entries, and the pages rendered with the sanitiser of
  #340; the page's docs confidentiality class gates who sees them
- **DOC-01.3** A reusable GitLab CI include `ulb-docs-check` runs the
  deterministic checks: OKF conformance (the rules of
  `cargo xtask okf-index`), `catalog-info.yaml` valid, confidentiality
  annotations present, links inside the bundle resolve
- **DOC-01.4** The ERP lists projects without bundle, with a broken
  bundle or with pages past `stale_after`
- **DOC-01.5** Search (palette, `SearchSource`) finds bundle pages of all
  readable projects by title

## Decisions

* **[V]** Path `okf/` at the repository root, the format this repository
  uses; `backstage.io/techdocs-ref: dir:okf` may point at it, so no
  second docs location is needed.
* **[V]** The repository is the source; the ERP never pushes, only
  merge requests (CAT-03).
* **[V]** The check is one binary command (`ulb okf:check` of the image or
  the xtask code as a small tool), not model judgement (standing rules).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
