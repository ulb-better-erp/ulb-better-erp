---
type: Requirements Acceptance
title: Acceptance criteria of the roles per phase (SLC-09)
description: Release scope of SLC-09 (product owner, project lead, experts and stakeholders per phase of a service draft); part of the service lifecycle concept, in release 1 by the owner's decision of 2026-12-17.
tags: [requirements, release, acceptance, service-lifecycle, slc, service]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-22T16:00:00Z }
sources:
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 18:02 UTC
    title: "nicht nach release 1.... das soll die zentrale idee der software sein ... daher muss das im ersten release drin sein was hier als konzept drin ist"
---

# Scope **[E]**

SLC-09 belongs to the concept [docs as code and service
lifecycle](/architecture/service-lifecycle.md), which the owner put into
release 1 ([owner]). Its rows stand on their own page so that its slices
do not all edit [the concept's page](/requirements/acceptance-service-lifecycle.md),
which many pull requests share.

# Rows

| Criterion | What is checked | Release 1 |
|---|---|---|
| SLC-09.1 | A new draft has a product owner, by default its creator, shown on its page; none is refused | gap #709 |
| SLC-09.2 | Project lead and experts per decision point are named; an unnameable account is refused like an unknown one | gap #709 |
| SLC-09.3 | An idea from the portal becomes a draft in phase 1 with the submitter as stakeholder | gap #709 |
| SLC-09.4 | An idea lists readable services with a similar name, never a hidden one | gap #709 |
| SLC-09.5 | A draft links one space from phase 2 on; earlier or a second one is refused | gap #709 |
| SLC-09.6 | The space page shows the linked draft's phase to whoever may read the draft | gap #709 |
| SLC-09.7 | The draft page shows the space's done and open work items to whoever may read the space | gap #709 |
| SLC-09.8 | The draft page lists missing fields, user stories and prototype for the next decision point with who delivers them | gap #709 |
| SLC-09.9 | The missing list also names arc42, class fields and contracts | gap #672 |
| SLC-09.10 | The product owner asks stakeholders for feedback; they see it with its deadline in the portal | gap #709 |
| SLC-09.11 | A stakeholder's answer is stored on the draft and shown to its editors, 404 for anyone else | gap #709 |
| SLC-09.12 | A decision point meeting is scheduled in the calendar and its result is the approval | gap #103 |
| SLC-09.13 | Register and draft page group the phases as Service Creation, Engineering and Management | gap #709 |
