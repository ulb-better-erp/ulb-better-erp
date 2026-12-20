---
type: Requirements Acceptance
title: Acceptance criteria of the service lifecycle concept
description: Release scope of the concept docs as code and service lifecycle (DOC, SLC, KNW, CLS); in release 1 by the owner's decision of 2026-12-17.
tags: [requirements, release, acceptance, service-lifecycle, docs-as-code]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-17T18:15:00Z }
sources:
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 18:02 UTC
    title: "nicht nach release 1.... das soll die zentrale idee der software sein ... daher muss das im ersten release drin sein was hier als konzept drin ist"
---

# Scope **[E]**

The owner decided on 2026-12-17 ([owner]) that the concept
[docs as code and service lifecycle](/architecture/service-lifecycle.md) is
the central idea of the platform and belongs to release 1: everything a
library like the ULB needs is done, communicated and documented in it,
with stakeholder management, agreements and service management. So every
requirement of the concept joins the scope of the
[main page](/requirements/acceptance.md) as a whole-ID `gap` row, and its
issues carry no `gespräch` (the queue ranks them as the main task). Release
1 is complete only when these rows have no `gap` left either.

# Rows

| Criterion | What is checked | Release 1 |
|---|---|---|
| CLS-01.1 | An editor sets the KPI class field V1 to V3; V4 is refused, a missing value takes the data class | test |
| CLS-01.2 | A service saved before the KPI group reads its data class as KPI class | test |
| CLS-01.3 | Metrics of a service are shown by the KPI class, also to whom the data class hides them | test |
| CLS-01.4 | KPI clearance below the data class gets only aggregates with every group at least the minimum rows | test |
| CLS-01.5 | The service page shows the four class groups side by side | test |
| CLS-01.6 | The catalog list shows the four class groups of each entry | test |
| CLS-01.7 | A class change from or to V3 applies only after a second person's approval | test |
| CLS-01.8 | A further class field in the definition appears in form, REST, MCP and page without code | test |
| CLS-02.1 | A requirement carries a class; a new one takes its service's docs class, else V2 | test |
| CLS-02.2 | A ticket carries a class; a new one takes its service's docs class, else V2 | test |
| CLS-02.3 | A wiki page carries a class V1 or V2; a new one takes its service's docs class, else V2; V3 is refused | test |
| CLS-02.4 | A knowledge article carries a class; a new one takes its service's docs class, else V2 | gap #687 |
| CLS-02.5 | A chat space carries its space's class, V2 by default | test |
| CLS-02.6 | An editor raises an artefact's class at once | test |
| CLS-02.7 | Lowering below the default waits for a second person and names a reason | gap #707 |
| CLS-02.8 | A personal data pattern on save proposes V3; a person decides | gap #707 |
| CLS-02.9 | Below the class, the page, REST and MCP answer 404 like a missing artefact | test |
| CLS-02.10 | Search and palette leave out artefacts above the clearance | test |
| CLS-02.11 | The MCP door leaves out artefacts above its clearance, also for a person cleared higher | test |
| CLS-02.12 | An export leaves out artefacts above the clearance | gap #676 |
| CLS-02.13 | Every artefact page shows its class badge | gap #707 |
| CLS-02.14 | Every artefact list shows each row's class badge | gap #707 |
| CLS-03 | KI-Freigabe nach Kontextklasse und Modell (whole requirement, split into criteria when its slice is built) | gap #708 |
| DOC-01 | OKF-Bündel in jedem GitLab-Projekt (whole requirement, split into criteria when its slice is built) | gap #672 |
| DOC-02 | Doku-Agent pflegt die Bündel aus Entscheidungen und Diskussionen (whole requirement, split into criteria when its slice is built) | gap #673 |
| DOC-03 | Repository-Informationen im ERP (whole requirement, split into criteria when its slice is built) | gap #674 |
| DOC-04 | Vertraulichkeitsklassen-Änderung als Merge Request (whole requirement, split into criteria when its slice is built) | gap #675 |
| DOC-05 | Automatisierte Berichte für die Verwaltung (whole requirement, split into criteria when its slice is built) | gap #676 |
| DOC-06 | Wiki als Fach-Bündel, verbunden mit den Technik-Bündeln (whole requirement, split into criteria when its slice is built) | gap #677 |
| DOC-07 | Doku-Gesundheit und Frische-Erinnerung (whole requirement, split into criteria when its slice is built) | gap #695 |
| DOC-08 | Projektvorlage für neue Dienste (whole requirement, split into criteria when its slice is built) | gap #696 |
| DOC-09 | Einarbeitungspfad (whole requirement, split into criteria when its slice is built) | gap #697 |
| KNW-01 | Wissensartikel aus Tickets und Self-Service (whole requirement, split into criteria when its slice is built) | gap #687 |
| KNW-02 | Kommunikationsplan je Dienst (whole requirement, split into criteria when its slice is built) | gap #688 |
| KNW-03 | Stakeholder-Landkarte (whole requirement, split into criteria when its slice is built) | gap #689 |
| KNW-04 | Zufriedenheit als Kennzahl (whole requirement, split into criteria when its slice is built) | gap #690 |
| KNW-05 | Glossar (whole requirement, split into criteria when its slice is built) | gap #691 |
| KNW-06 | Gremien und Beschlüsse (whole requirement, split into criteria when its slice is built) | gap #692 |
| KNW-07 | Partner, Verbünde und Förderprojekte (whole requirement, split into criteria when its slice is built) | gap #693 |
| KNW-08 | Ansprechpartner je Thema (whole requirement, split into criteria when its slice is built) | gap #694 |
| KNW-09 | Vorlagen und eingebettete Listen im Wiki (whole requirement, split into criteria when its slice is built) | gap #710 |
| SLC-01 | Durchgängiger Lebenszyklus am Dienst (whole requirement, split into criteria when its slice is built) | gap #679 |
| SLC-02 | Leichtgewichtiges Change Management (whole requirement, split into criteria when its slice is built) | gap #680 |
| SLC-03 | Problem Management und bekannte Fehler (whole requirement, split into criteria when its slice is built) | gap #681 |
| SLC-04 | Statusseite, Wartung und Notfallplan je Dienst (whole requirement, split into criteria when its slice is built) | gap #682 |
| SLC-05 | Releases und Umgebungen am Dienst (whole requirement, split into criteria when its slice is built) | gap #683 |
| SLC-06 | Verträge und Lieferanten am Dienst (whole requirement, split into criteria when its slice is built) | gap #684 |
| SLC-07 | Service-Review und Verbesserungsregister (whole requirement, split into criteria when its slice is built) | gap #685 |
| SLC-08 | Stilllegung eines Dienstes (whole requirement, split into criteria when its slice is built) | gap #686 |
| SLC-09 | Rollen und Stakeholder-Beteiligung je Phase (whole requirement, split into criteria when its slice is built) | gap #709 |
