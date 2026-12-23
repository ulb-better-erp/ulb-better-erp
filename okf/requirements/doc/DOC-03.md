---
type: Requirement
title: "DOC-03 Repository-Informationen im ERP"
description: "Requirement DOC-03 (software-catalog) from a conversation of 2026-12-17: the ERP shows repository facts (README, releases, CI state, owners, SBOM) per catalog entity."
tags: [requirements, doc, docs-as-code, gitlab, catalog, sbom]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 674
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

# DOC-03 Repository-Informationen im ERP

The owner's words ([owner]):

> lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte? hast du eine empfehlung? ich würde gerne sehen, dass alle projekte in gitlab ein okf bundle vault pflegen, indem der agent dies automatisiert pflegt bei entscheidungen und diskussionen. was könnte man da als erp system von nutzen? zB backstage service katalog und abhängigkeiten wäre ja hier spannend mithilfe einer einfachen yaml sprache? und dann würde man sicher noch gerne im erp auf informationen zugreifen können aus den repositories. oder aber auch updates von vertraulichkeitsklassen automatisiert als MR in repos anlegen, um den technikern eine leichte arbeit zu ermöglichen mit KI und der verwaltung eine automatisierte informationsbeschaffung anhand dieser datenbereitstellung zu bieten. was gäbe es noch? ideen bau daraus ein konzept aus

## Criteria

- **DOC-03.1** The catalog entity page shows for each linked project:
  README (sanitised), newest releases and tags, the pipeline state of the
  default branch, CODEOWNERS
- **DOC-03.2** A CycloneDX SBOM produced by the project's CI is read; the
  page lists components and licences, and the ERP lists which entities use
  a given component and version
- **DOC-03.3** All of it is read with the request budget of gitlab-sync
  (only changed blobs and artefacts cost a request) and shown under the
  entity's confidentiality class
- **DOC-03.4** The same facts are available as MCP and REST answers with
  the asking person's rights

## Decisions

* **[E]** No asset management (GRD-13): the SBOM lists software components
  of a service, it is no inventory of licences or devices.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
