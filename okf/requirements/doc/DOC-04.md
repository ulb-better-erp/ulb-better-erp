---
type: Requirement
title: "DOC-04 Vertraulichkeitsklassen-Änderung als Merge Request"
description: "Requirement DOC-04 (software-catalog) from a conversation of 2026-12-17: a class change decided in the ERP opens merge requests in the affected repositories."
tags: [requirements, doc, docs-as-code, confidentiality, gitlab, merge-request]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 675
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

# DOC-04 Vertraulichkeitsklassen-Änderung als Merge Request

The owner's words ([owner]):

> lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte? hast du eine empfehlung? ich würde gerne sehen, dass alle projekte in gitlab ein okf bundle vault pflegen, indem der agent dies automatisiert pflegt bei entscheidungen und diskussionen. was könnte man da als erp system von nutzen? zB backstage service katalog und abhängigkeiten wäre ja hier spannend mithilfe einer einfachen yaml sprache? und dann würde man sicher noch gerne im erp auf informationen zugreifen können aus den repositories. oder aber auch updates von vertraulichkeitsklassen automatisiert als MR in repos anlegen, um den technikern eine leichte arbeit zu ermöglichen mit KI und der verwaltung eine automatisierte informationsbeschaffung anhand dieser datenbereitstellung zu bieten. was gäbe es noch? ideen bau daraus ein konzept aus

## Criteria

- **DOC-04.1** After a confidentiality class of an entity changes in the
  ERP (raising to V3 through the four-eyes approval), the ERP opens a
  merge request in every linked project: annotations
  `ulb/confidentiality-data`, `-code`, `-kpi`, `-docs` (groups of CLS-01) in `catalog-info.yaml`
  and a log entry in the OKF bundle
- **DOC-04.2** The merge request carries a checklist from a rule file per
  class (what the class requires technically); rules a script can check
  are added as CI checks in the same merge request, the AI only proposes
  the remaining code changes
- **DOC-04.3** Until merged, the ERP shows "decided Vn, repository Vm" on
  the entity and in a list for the administration
- **DOC-04.4** A change of the annotation in the repository alone does not
  change the class; it is reported as a deviation
- **DOC-04.5** Connections and BI keep following the class decided in the
  ERP (#366 ff.)

## Decisions

* **[V]** The ERP stays the source of the class; the repository gets a
  copy. This revises the earlier [V] of #338 that nothing of the class goes
  into the YAML.
* **[V]** Annotation prefix `ulb/` (to be confirmed).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
