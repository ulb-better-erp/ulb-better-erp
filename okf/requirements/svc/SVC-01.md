---
type: Requirement
title: "SVC-01 Service-Engineering-Prozess abbilden"
description: "Requirement SVC-01 (service-catalog) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, svc, service-catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 491
x-ulb-origin: source-2026-12-08
x-ulb-system: service-catalog
x-ulb-aspects: 63ea76c18d9046f0
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# SVC-01 Service-Engineering-Prozess abbilden

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #491.

**Als** Abteilung **möchte ich**, dass die Plattform den Service-Engineering-Prozess aus dem Handbuch abbildet (fünf Phasen mit Entscheidungspunkten), in dem wir uns bewegen wollen.
- Begründung: „hier wird ein service engineering prozess beschrieben, in dem wir uns bewegen wollen für einen servicekatalog, den wir auch betreiben“.
- Quelle: Chat (PDFs).
- Status: entschieden.

## Criteria

- **SVC-01.1** Five phases of service engineering with a decision point between each two
- **SVC-01.2** A draft lacking any field mandatory at a decision point is refused with that field named
- **SVC-01.3** An edit never empties a field a decision point the draft passed needed
- **SVC-01.4** A draft moves through the phases on the platform

## Related (concept of 2026-12-17)

The service lifecycle concept builds on these five phases without changing
them: roles and stakeholder tasks per phase in
[SLC-09](/requirements/slc/SLC-09.md), the operating practices after phase 5
in [SLC-01](/requirements/slc/SLC-01.md), the decision point in operation in
[SLC-07](/requirements/slc/SLC-07.md) and retirement in
[SLC-08](/requirements/slc/SLC-08.md). They belong to release 1 by the owner's
decision of 2026-12-17 18:02 UTC
([acceptance](/requirements/acceptance-service-lifecycle.md)); SVC-01 itself
keeps its criteria.
