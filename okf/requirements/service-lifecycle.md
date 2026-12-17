---
type: Requirements
title: Requirements of the service lifecycle concept
description: The 30 requirements of the concept docs as code and service lifecycle (CLS, DOC, KNW, SLC), one file each; this table defines the IDs for the release scope.
tags: [requirements, service-lifecycle, docs-as-code, confidentiality]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-17T18:20:00Z }
---

# Requirements

The concept is on [service lifecycle](/architecture/service-lifecycle.md);
each requirement has its own file with the owner's words, criteria and
decisions. In release 1 by the owner's decision of 2026-12-17
([acceptance](acceptance-service-lifecycle.md)).

| ID | Requirement | Issue |
|---|---|---|
| CLS-01 | [Klassengruppen je Dienst: Daten, Code, Kennzahlen, Doku](cls/CLS-01.md) | #706 |
| CLS-02 | [Vertraulichkeitsklasse je Artefakt im ERP](cls/CLS-02.md) | #707 |
| CLS-03 | [KI-Freigabe nach Kontextklasse und Modell](cls/CLS-03.md) | #708 |
| DOC-01 | [OKF-Bündel in jedem GitLab-Projekt](doc/DOC-01.md) | #672 |
| DOC-02 | [Doku-Agent pflegt die Bündel aus Entscheidungen und Diskussionen](doc/DOC-02.md) | #673 |
| DOC-03 | [Repository-Informationen im ERP](doc/DOC-03.md) | #674 |
| DOC-04 | [Vertraulichkeitsklassen-Änderung als Merge Request](doc/DOC-04.md) | #675 |
| DOC-05 | [Automatisierte Berichte für die Verwaltung](doc/DOC-05.md) | #676 |
| DOC-06 | [Wiki als Fach-Bündel, verbunden mit den Technik-Bündeln](doc/DOC-06.md) | #677 |
| DOC-07 | [Doku-Gesundheit und Frische-Erinnerung](doc/DOC-07.md) | #695 |
| DOC-08 | [Projektvorlage für neue Dienste](doc/DOC-08.md) | #696 |
| DOC-09 | [Einarbeitungspfad](doc/DOC-09.md) | #697 |
| KNW-01 | [Wissensartikel aus Tickets und Self-Service](knw/KNW-01.md) | #687 |
| KNW-02 | [Kommunikationsplan je Dienst](knw/KNW-02.md) | #688 |
| KNW-03 | [Stakeholder-Landkarte](knw/KNW-03.md) | #689 |
| KNW-04 | [Zufriedenheit als Kennzahl](knw/KNW-04.md) | #690 |
| KNW-05 | [Glossar](knw/KNW-05.md) | #691 |
| KNW-06 | [Gremien und Beschlüsse](knw/KNW-06.md) | #692 |
| KNW-07 | [Partner, Verbünde und Förderprojekte](knw/KNW-07.md) | #693 |
| KNW-08 | [Ansprechpartner je Thema](knw/KNW-08.md) | #694 |
| KNW-09 | [Vorlagen und eingebettete Listen im Wiki](knw/KNW-09.md) | #710 |
| SLC-01 | [Durchgängiger Lebenszyklus am Dienst](slc/SLC-01.md) | #679 |
| SLC-02 | [Leichtgewichtiges Change Management](slc/SLC-02.md) | #680 |
| SLC-03 | [Problem Management und bekannte Fehler](slc/SLC-03.md) | #681 |
| SLC-04 | [Statusseite, Wartung und Notfallplan je Dienst](slc/SLC-04.md) | #682 |
| SLC-05 | [Releases und Umgebungen am Dienst](slc/SLC-05.md) | #683 |
| SLC-06 | [Verträge und Lieferanten am Dienst](slc/SLC-06.md) | #684 |
| SLC-07 | [Service-Review und Verbesserungsregister](slc/SLC-07.md) | #685 |
| SLC-08 | [Stilllegung eines Dienstes](slc/SLC-08.md) | #686 |
| SLC-09 | [Rollen und Stakeholder-Beteiligung je Phase](slc/SLC-09.md) | #709 |
