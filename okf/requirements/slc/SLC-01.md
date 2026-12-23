---
type: Requirement
title: "SLC-01 Durchgängiger Lebenszyklus am Dienst"
description: "Requirement SLC-01 (service-catalog), conversation 2026-12-17: one service page carries the whole lifecycle; every lifecycle record links to its service."
tags: [requirements, slc, service, lifecycle, fitsm]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 679
x-ulb-origin: conversation
x-ulb-system: service-catalog
x-ulb-aspects: 8249d362a8b3590b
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

# SLC-01 Durchgängiger Lebenszyklus am Dienst

The owner's words ([owner-sm]):

> was ist für service management noch wichtig? was sollte man für ein leichtgewichtiges system noch nutzen, um ein service lifecycle voll abzubilden? tickets und task management, sowie projektmanagement haben wir ja schon besprochen.
>
> was wäre noch hilfreich in unserem wissens und stakeholder management gut zu haben in einem globalen erp system?

and, on the ideas of the concept ([owner-go]):

> ja pack sie mit ein. schaue nach lücken, widersprüchen etc. und baue mir das so auf, dass ein sauberer lifecycle aufgebaut wird

The idea came from the concept ([concept]); the owner asked to include
it and to build a clean service lifecycle from the ideas.

**Story:** **Als** Dienstverantwortung **möchte ich** auf einer Seite je Dienst den ganzen Lebenszyklus sehen, von der Idee über Betrieb bis zur Stilllegung, mit allem, was im Betrieb dazu entsteht, **damit** der Lebenszyklus ohne Lücken an einem Ort liegt.

## Criteria

The owner's six criteria, kept as written:

- (.1) The service page shows the engineering phase (SVC-01) and, from phase 5 on, the operating practices: changes, problems, releases, status and maintenance, contracts, reviews, retirement
- (.2) Every record of SLC-02 to SLC-08 and KNW-01 names exactly one service of the core data set (by its ID); a record without service is refused
- (.3) Which practices are offered follows the phase: before phase 5 only planned releases and changes of the implementation, from phase 5 all, after "Außer Betrieb" read only
- (.4) A lifecycle overview lists all internal services with phase, retirement status, open changes, open problems and the date of the next review
- (.5) The practices follow FitSM as a lightweight frame; the page names the FitSM process of each practice
- (.6) Roles and stakeholder tasks per phase follow SLC-09; the class of every record follows CLS-01 and CLS-02

Split into one checkable aspect each (rows on [their own acceptance page](/requirements/acceptance-service-page.md)):

- **SLC-01.1** (.1) A reader opens a service page in any phase; it shows the engineering phase with number, name and phase group
- **SLC-01.2** (.1) A reader opens a service in phase 5; the page lists the practices Changes, Probleme, Releases, Status und Wartung, Verträge, Reviews, Stilllegung and Wissen
- **SLC-01.3** (.1) The section Changes shows the changes of this service
- **SLC-01.4** (.1) The section Probleme shows the problems of this service
- **SLC-01.5** (.1) The section Status und Wartung shows status and planned maintenance of this service
- **SLC-01.6** (.1) The section Releases shows releases and environments of this service
- **SLC-01.7** (.1) The section Verträge shows the contracts of this service
- **SLC-01.8** (.1) The section Reviews shows the reviews of this service
- **SLC-01.9** (.1) The section Stilllegung shows "Abgekündigt" or "Außer Betrieb" for a service whose end is announced or reached, and that nothing is due otherwise
- **SLC-01.10** (.1) The section Wissen shows the knowledge articles of this service
- **SLC-01.11** (.2) A practice whose records do not carry one mandatory reference to a service of the catalog stops the application's start, naming the practice
- **SLC-01.12** (.2) A caller creates a record of any practice without a service (refused with the field `service` named) or with a service they may not read (404); nothing is stored
- **SLC-01.13** (.3) On a service in phases 1 to 4 the page offers Releases and Changes, and Verträge from phase 2, and no other practice
- **SLC-01.14** (.3) On a service in phase 5 the page offers every practice
- **SLC-01.15** (.3) On a service "Außer Betrieb" the page shows every practice as read only
- **SLC-01.16** (.3) A caller writes a record of a practice the phase does not offer, or of a service "Außer Betrieb"; it is refused for every practice
- **SLC-01.17** (.4) The lifecycle overview lists every service the reader may read with phase and retirement status; a hidden service never appears
- **SLC-01.18** (.4) The overview shows the open changes of each service
- **SLC-01.19** (.4) The overview shows the open problems of each service
- **SLC-01.20** (.4) The overview shows the date of the next review of each service
- **SLC-01.21** (.5) The service page names the FitSM process beside each practice
- **SLC-01.22** (.6) On a service in phase 5 the page still shows the persons and the feedback of SLC-09
- **SLC-01.23** (.6) A practice whose records are artefacts of their own registers their type as classed (CLS-02); one that does not stops the application's start

## Decisions

* **[V]** FitSM as the frame (lightweight, free, made for research institutions); the five HSE phases stay the engineering part (SVC-01), FitSM's operating processes hang off phase 5.
* **[V]** Only internal services of the ULB (SVC-09, SVC-10); the ServiceManager keeps external services.
* **[E]** No costs (GRD-12) and no asset management (GRD-13): the FitSM parts on budgeting and on configuration items other than software and services are left out.
* **[V]** 2026-12-23: SLC-01 is built as a frame that the practices plug into: a closed list of eight practices (the seven of (.1) plus Wissen, since (.2) covers KNW-01), each registered by the bundle that builds it through a hook of the platform, so neither the catalog depends on the practice bundles nor they on the catalog. A ninth practice is a requirement change. One shared rule decides per practice, phase and retirement whether it is offered, writable or read only, and every practice calls one shared gate before it stores a record; a check at start refuses a practice whose table lacks a mandatory reference to the service, whose create command lacks a required `service`, or whose own artefacts have no class.
* **[V]** 2026-12-23: a lifecycle record names the service by its number (`SV-<n>`); the class default of artefacts that name a software catalog entity stays the CLS-02 rule.
* **[V]** 2026-12-23: contracts are offered from phase 2, departing from the literal (.3), because SLC-09's missing list asks for contracts before a decision point; changes and releases are offered from phase 1 (narrower limits are the practices' own). "Abgekündigt" still writes; only "Außer Betrieb" is read only.
* **[V]** 2026-12-23: FitSM processes (FitSM-1 names, shown in English with their abbreviation): Changes Change Management (CHM), Probleme Problem Management (PM), Status und Wartung Service Availability and Continuity Management (SACM), Releases Release and Deployment Management (RDM), Verträge Supplier Relationship Management (SUPPM), Reviews Continual Service Improvement (CSI), Stilllegung Service Portfolio Management (SPM), Wissen Incident and Service Request Management (ISRM).
* **[V]** 2026-12-23: the overview is its own page reached from the navigation; a practice not yet built or switched off shows no count ("noch nicht verfügbar"), never 0. Counts include only records the reader may read. A missing or unreadable service answers 404, a missing `service` input 422 naming the field, a practice the phase does not offer or a service out of service 422. The registry itself runs the gate before every write a practice names, so no practice can skip it; the start check sees the declaration, and a test over every registered practice checks that the declared column is a NOT NULL reference to the service.
* **[V]** 2026-12-23: until SLC-08 (#686) builds the retirement steps, tests and demo data set the retirement state directly. The rows of a practice not yet built (.3 to .8, .10, .12, .16, .18 to .20) flip in that practice's pull request; the generic checks of .12 and .16 then cover every later practice without a new row.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
