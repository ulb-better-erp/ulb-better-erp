---
type: Requirements Acceptance
title: Acceptance criteria of the lifecycle on the service page (SLC-01)
description: Release scope of SLC-01 (one service page with the whole lifecycle, phase-dependent practices, lifecycle overview, FitSM names); part of the service lifecycle concept, in release 1 by the owner's decision of 2026-12-17.
tags: [requirements, release, acceptance, service-lifecycle, slc, service]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-23T08:00:00Z }
sources:
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 18:02 UTC
    title: "nicht nach release 1.... das soll die zentrale idee der software sein ... daher muss das im ersten release drin sein was hier als konzept drin ist"
---

# Scope **[E]**

SLC-01 belongs to the concept [docs as code and service
lifecycle](/architecture/service-lifecycle.md), which the owner put into
release 1 ([owner]). Its rows stand on their own page so that its slices
do not all edit [the concept's page](/requirements/acceptance-service-lifecycle.md),
which many pull requests share. The rows of a practice flip in the pull
request that builds the practice.

# Rows

| Criterion | What is checked | Release 1 |
|---|---|---|
| SLC-01.1 | A service page shows the engineering phase with number, name and phase group in every phase | gap #679 |
| SLC-01.2 | A service in phase 5 lists the eight practices on its page | gap #679 |
| SLC-01.3 | The section Changes shows the changes of the service | gap #680 |
| SLC-01.4 | The section Probleme shows the problems of the service | gap #681 |
| SLC-01.5 | The section Status und Wartung shows status and planned maintenance of the service | gap #682 |
| SLC-01.6 | The section Releases shows releases and environments of the service | gap #683 |
| SLC-01.7 | The section Verträge shows the contracts of the service | gap #684 |
| SLC-01.8 | The section Reviews shows the reviews of the service | gap #685 |
| SLC-01.9 | The section Stilllegung shows "Abgekündigt" or "Außer Betrieb", otherwise that nothing is due | gap #679 |
| SLC-01.10 | The section Wissen shows the knowledge articles of the service | gap #687 |
| SLC-01.11 | A practice without a mandatory service reference stops the start, naming the practice | gap #679 |
| SLC-01.12 | A record without a readable service is refused with `service` named, nothing stored, for every practice | gap #680 |
| SLC-01.13 | In phases 1 to 4 only Releases, Changes and, from phase 2, Verträge are offered | gap #679 |
| SLC-01.14 | In phase 5 every practice is offered | gap #679 |
| SLC-01.15 | On a service "Außer Betrieb" every practice is read only | gap #679 |
| SLC-01.16 | A write the phase does not offer, or on a service "Außer Betrieb", is refused for every practice | gap #680 |
| SLC-01.17 | The overview lists every readable service with phase and retirement status, never a hidden one | gap #679 |
| SLC-01.18 | The overview shows the open changes of each service | gap #680 |
| SLC-01.19 | The overview shows the open problems of each service | gap #681 |
| SLC-01.20 | The overview shows the date of the next review of each service | gap #685 |
| SLC-01.21 | The service page names the FitSM process beside each practice | gap #679 |
| SLC-01.22 | A service in phase 5 still shows the persons and the feedback of SLC-09 | gap #679 |
| SLC-01.23 | A practice with artefacts of its own registers them as classed, else the start stops | gap #679 |
