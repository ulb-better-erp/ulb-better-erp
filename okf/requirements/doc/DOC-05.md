---
type: Requirement
title: "DOC-05 Automatisierte Berichte für die Verwaltung"
description: "Requirement DOC-05 (bi-platform) from a conversation of 2026-12-17: catalog, classes, bundles and SBOMs feed reports and the BI chat for the administration."
tags: [requirements, doc, docs-as-code, bi, reports, confidentiality]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 676
x-ulb-origin: conversation
x-ulb-system: bi-platform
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

# DOC-05 Automatisierte Berichte für die Verwaltung

The owner's words ([owner]):

> lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte? hast du eine empfehlung? ich würde gerne sehen, dass alle projekte in gitlab ein okf bundle vault pflegen, indem der agent dies automatisiert pflegt bei entscheidungen und diskussionen. was könnte man da als erp system von nutzen? zB backstage service katalog und abhängigkeiten wäre ja hier spannend mithilfe einer einfachen yaml sprache? und dann würde man sicher noch gerne im erp auf informationen zugreifen können aus den repositories. oder aber auch updates von vertraulichkeitsklassen automatisiert als MR in repos anlegen, um den technikern eine leichte arbeit zu ermöglichen mit KI und der verwaltung eine automatisierte informationsbeschaffung anhand dieser datenbereitstellung zu bieten. was gäbe es noch? ideen bau daraus ein konzept aus

## Criteria

- **DOC-05.1** A pipeline writes catalog entities, classes, deviations,
  owners, docs freshness and SBOM components into gold tables, split per
  class like the other gold tables
- **DOC-05.2** Certified reports: services per class and deviations, a
  draft record of processing activities (Art. 30 GDPR) from catalog, data
  class and a field "personal data", licences and third-party components,
  services without owner or docs, decisions per team and period
- **DOC-05.3** The BI chat answers questions on these models only with
  the asking person's rights (BI-16)

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
