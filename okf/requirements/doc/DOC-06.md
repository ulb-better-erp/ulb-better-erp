---
type: Requirement
title: "DOC-06 Wiki als Fach-Bündel, verbunden mit den Technik-Bündeln"
description: "Requirement DOC-06 (wiki) from a conversation of 2026-12-17: wiki pages for requirements and service engineering link by ID to repository decisions; one index for people and AI."
tags: [requirements, doc, docs-as-code, wiki, okf, mcp, knowledge]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T12:30:00Z }
x-ulb-issue: 677
x-ulb-origin: conversation
x-ulb-system: wiki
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

# DOC-06 Wiki als Fach-Bündel, verbunden mit den Technik-Bündeln

The owner's words ([owner-wiki]), following [owner]:

> beim konzept: wiki ist genau der punkt. wie kann man die punkte zusammenbringen? also das man imi wiki der erp software anforderungen und service engineering betreiben kann und man dann im okf bundle technische entscheidungen und schlussfolgerungen protokolliert. wie kann man das zusammen bringen, sodass KI zB auch diese informationen aufgreifen kann? ideen?

## Criteria

- **DOC-06.1** Wiki pages of a space (GitLab group wiki, #35) carry OKF
  front matter; the ERP editor shows it as form fields, nobody types YAML;
  the check of DOC-01.3 runs on the wiki repository too
- **DOC-06.2** Requirements, services (core data set) and catalog entities
  have stable IDs; an OKF page in a repository names them in `sources`
  (for example `erp:requirement/ANF-12`)
- **DOC-06.3** The ERP derives the reverse links: a requirement or
  service page lists the decisions of all repositories that name it, no
  one maintains back links by hand
- **DOC-06.4** The ERP keeps one index over wiki and bundle pages with
  class (CLS-02), space and the links of DOC-06.2; MCP tools
  `knowledge.search`, `knowledge.related` and `knowledge.page` answer
  with footnotes, the asking person's rights and the model's clearance
  (CLS-03)
- **DOC-06.5** No content is copied across class borders: a repository
  links a wiki page by ID only
- **DOC-06.6** When a technical decision has domain consequences (SLA,
  class, dependency on another service), the agent of DOC-02 proposes
  a change to the service or requirement page as a draft that goes through
  the normal approval

## Decisions

* **[V]** Wiki = domain bundle (why and what), repository `okf/` =
  technical bundle (how and with what consequence); the service is the
  hinge: space, service catalog, software catalog system, repositories.
* **[V]** AI reads through the index at run time instead of copies in the
  repository, so classes and rights stay in force.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
