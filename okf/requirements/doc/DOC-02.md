---
type: Requirement
title: "DOC-02 Doku-Agent pflegt die Bündel aus Entscheidungen und Diskussionen"
description: "Requirement DOC-02 (ai-agent) from a conversation of 2026-12-17: a central agent proposes OKF pages from marked decisions as merge requests, never merges."
tags: [requirements, doc, docs-as-code, okf, agent, gitlab]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 673
x-ulb-origin: conversation
x-ulb-system: ai-agent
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

# DOC-02 Doku-Agent pflegt die Bündel aus Entscheidungen und Diskussionen

The owner's words ([owner]):

> lass uns mal kurz diskutieren, wie docs as code mit unserer erp plattform funktionieren könnte? hast du eine empfehlung? ich würde gerne sehen, dass alle projekte in gitlab ein okf bundle vault pflegen, indem der agent dies automatisiert pflegt bei entscheidungen und diskussionen. was könnte man da als erp system von nutzen? zB backstage service katalog und abhängigkeiten wäre ja hier spannend mithilfe einer einfachen yaml sprache? und dann würde man sicher noch gerne im erp auf informationen zugreifen können aus den repositories. oder aber auch updates von vertraulichkeitsklassen automatisiert als MR in repos anlegen, um den technikern eine leichte arbeit zu ermöglichen mit KI und der verwaltung eine automatisierte informationsbeschaffung anhand dieser datenbereitstellung zu bieten. was gäbe es noch? ideen bau daraus ein konzept aus

## Criteria

- **DOC-02.1** The agent reads only marked events: merged merge requests
  and closed issues of the project, GitLab comments with the label or
  keyword `entscheidung`, ERP chat messages marked "als Entscheidung
  festhalten", finished approvals, solved tickets and meeting notes linked
  to the project's catalog entity
- **DOC-02.2** It writes one OKF page per decision (type Decision, marker
  [E]/[V]/[U]), a log entry and `open-points.md` changes; every claim has
  a footnote to its source and `generated` names the agent
- **DOC-02.3** It proposes at most one collecting merge request per
  project and day on a branch `docs-agent/*`; an open one is extended,
  not duplicated; it never pushes to the default branch and never merges
- **DOC-02.4** Class barrier (the rule of CLS-03): content from a source of a higher
  confidentiality class than the repository's docs class is never
  written; the page then says that a decision exists and links the ERP
- **DOC-02.5** Pages carry no assessment of persons and no names other
  than roles and teams; the source link leads to the discussion
- **DOC-02.6** Every run is recorded (inputs, model, produced text),
  readable by the operator

## Decisions

* **[V]** Central in bundle `ai-agent` (#85) with the centrally
  configured LLM providers, writing through the outbox like #339; a
  service account with rights only on `docs-agent/*` branches and merge
  requests.
* **[U]** Before building: whether an agent that summarises discussions
  needs the staff council's consent (co-determination).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
