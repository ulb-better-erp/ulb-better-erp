---
type: Requirements Trace
title: Requirements trace
description: Every requirement ID of the OKF with the issues or pages that carry it; cargo xtask requirement-trace keeps it complete.
tags: [requirements, traceability, issues, ci]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T07:00:00Z }
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08
---

# Rule

Every requirement ID that a requirements page defines (a heading `### ID` in
the [source](/requirements/source-2026-12-08.md), or the first cell of a
table row on a page of type `Requirements`) has exactly one row here, and
every row names at least one issue (`#n`) or links an OKF page that says
where it went. `cargo xtask requirement-trace` (CI job "Fragments and OKF
log") fails otherwise, and on a row whose ID no page defines or whose link
points to no page.

The issue numbers were read from the titles and bodies of all issues on
2026-12-14; a new issue that serves a requirement adds its number here.

# Trace

| ID | Requirement | Traced to |
|---|---|---|
| GRD-01 | GitLab als Datenplattform | #17, #18, #287 |
| GRD-02 | Anreicherung mit SQLite | [open points](/open-points.md) Q2: replaced by PostgreSQL (owner) |
| GRD-03 | GitLab Ultimate, self-managed, neueste stabile Version | #17, #18 |
| GRD-04 | Wiki für Dokumentation, Nextcloud für Dateien | #32, #33, #34, #35 |
| GRD-05 | Eigenentwicklung in TypeScript | [open points](/open-points.md) Q5: replaced by Laravel for Rust (owner) |
| GRD-06 | Vorbild Stackfield und Businessmap | #5, #10 |
| GRD-07 | GitLab als zweite Ansicht auf den Workflow | #17, #19, #291 |
| GRD-08 | Teams können nur in GitLab arbeiten | #17, #19, #291 |
| GRD-09 | GitLab bleibt Datenspeicher auch ohne Code | #17, #19 |
| GRD-10 | GitLab-Ordnung nach Organisation | #5, #7, #17, #18, #287 |
| GRD-11 | Ein Service gehört genau einem Team | #5, #7 |
| GRD-12 | Kosten bleiben außen vor | #58 |
| GRD-13 | Kein Asset-Management | #67, #68 |
| GRD-14 | MCP-Schnittstelle für KI mit uniGPT | #5, #13, #85, #86, #119 |
| GRD-15 | Anmeldung über GitLab-Accounts | #5, #8 |
| BRD-01 | Kanban mit Swimlanes und verbundenen Zellen | #25, #27, #223, #284 |
| BRD-02 | Prioritäten-Queue als Lane | #25, #28 |
| BRD-03 | Unterspalten „in Arbeit“ und „fertig“ | #25, #26 |
| BRD-04 | Dichtes Board mit WIP-Grenzen im Spaltenkopf | #25, #26, #220, #284 |
| BRD-05 | Räume | #5, #10 |
| BRD-06 | Mehrere Work Items aus einem Ticket, auch im selben Raum | #48, #51 |
| WI-01 | Erst Kurzinfo, dann ganze Seite | #21, #22, #321 |
| WI-02 | Chat bleibt immer sichtbar | #5, #15 |
| WI-03 | Verweise als Badges mit Kurzinfo | #5, #11, #265, #287 |
| WI-04 | Historie eines Work Items | #5, #12, #21, #23, #147, #148, #149 |
| WI-05 | Verknüpfung zwischen Work Items | #21, #23 |
| WI-06 | Ticket und Work Item verknüpft | #21, #24, #48, #51 |
| WI-07 | Checklisten | #21, #23 |
| WI-08 | Detail-Ansicht wählbar | #21, #22 |
| WI-09 | Ein Work Item gehört genau einem Team | #21, #24 |
| WI-10 | Work Items bearbeiten, Merge Requests im Überblick | #17, #20 |
| WI-11 | Thread, Details, GitLab und Dateien eng am Work Item | #21, #22 |
| CHT-01 | Eigener Chat mit Räumen | #29, #30, #283, #320, #321, #323 |
| CHT-02 | Chat rechts, immer sichtbar, einklappbar | #5, #15, #29, #30 |
| CHT-03 | Raum-Chat und Thread je Artefakt | #29, #30, #283, #322, #323, #324, #326 |
| CHT-04 | Bezug zum offenen Artefakt | #29, #31, #321 |
| CHT-05 | Befehle mit /, # und @ | #29, #31 |
| CHT-06 | Wiki und Work Item verbunden | #34, #36 |
| CHT-07 | Dateien als Liste mit Herkunfts-Badge | #32, #33 |
| CHT-08 | Wiki liegt beim Raum | #5, #10, #34, #35, #320 |
| ANF-01 | Vollwertiges Anforderungsmanagement | #71, #72 |
| ANF-02 | Nachverfolgung bis in die Umgebungen | #17, #20, #71, #73, #289 |
| ANF-03 | Fortschritt ohne Vollautomatisierung | #71, #73, #289 |
| ANF-04 | Freigabe nach Rollen | #5, #9, #43, #44, #286 |
| ANF-05 | Freigaberegeln an Typ und Raum | #43, #44 |
| ANF-06 | RACI oder passendere Methode | #43, #45 |
| ANF-07 | Bilder mit Markierungen in Beschreibungen | #71, #72 |
| ANF-08 | Freigaben rechts neben dem Dokument | #43, #45 |
| ANF-09 | Nichts nachbauen, was GitLab zeigt | #17, #19, #291 |
| ANF-10 | Verknüpfung mit Penpot | #78, #79 |
| ANF-11 | Stakeholder reichen Anforderungen ein | #71, #74 |
| STK-01 | Rückmeldung zum Stand und zur Umgebung | #75, #76, #289 |
| STK-02 | Schlanke, eigene Sicht | #75, #76 |
| STK-03 | Funktionsumfang der Stakeholder-Sicht | #75, #77, #286, #322 |
| STK-04 | Stand in Klartext-Stufen | #75, #76, #289 |
| STK-05 | Product Owner bekommt dieselbe schlanke Sicht | #75, #76 |
| SVC-01 | Service-Engineering-Prozess abbilden | #90, #91, #292 |
| SVC-02 | Kerndatensatz Service befüllen und per API bereitstellen | #90, #92, #292 |
| SVC-03 | Entscheidungspunkte über Unterspalten | #90, #91, #292 |
| SVC-04 | Nach Freigabe automatisch in die nächste Phase | #90, #91 |
| SVC-05 | Terminplanung für Entscheidungspunkte | #40, #42, #103, #105 |
| SVC-06 | Serviceentwurf ergänzt das Service Register | #90, #92, #292 |
| SVC-07 | Ressourcenplanung am Serviceentwurf | #59, #61 |
| SVC-08 | Nur auf Deutsch | #90, #92 |
| SVC-09 | Interner Servicekatalog, ServiceManager bleibt für externe Dienste | #90, #92 |
| SVC-10 | Katalog nur für die ULB | #90, #92 |
| SVC-11 | Kennzahlen am Service nur für bestimmte Rollen | #90, #93 |
| TKT-01 | Ticketsystem statt OTRS | #48, #49 |
| TKT-02 | Typisches Service-Management | #48, #49 |
| TKT-03 | Service-Team arbeitet nur in der Plattform | #48, #49 |
| TKT-04 | Schnell, ohne Ladezeiten | #48, #49, #192, #229 |
| TKT-05 | Textbausteine, Notizen, Fristen und Status | #48, #50 |
| TKT-06 | Rückmeldungen konfigurierbar | #5, #14, #37, #39, #152, #283, #324 |
| TKT-07 | Abläufe je Kategorie bzw. SLA | #46, #47 |
| TKT-08 | Abläufe und SLAs zentral gepflegt | #46, #47 |
| TKT-09 | Ein Ticket für mehrere Teams | #24, #48, #51 |
| TKT-10 | Verteilung von Tickets | #48, #52, #85, #87 |
| TKT-11 | Anfragen mit und ohne Login | #5, #8, #40, #41 |
| TKT-12 | Notfall: Work Item direkt aus der Notfallkarte | #48, #53 |
| AUT-01 | Automatisierungen im Workflow | #80, #81 |
| AUT-02 | Workflows in GitLab CI auslösen | #80, #83 |
| AUT-03 | KI-Agent mit Bestätigung | #85, #86 |
| AUT-04 | Werkzeuge nachrüstbar | #80, #81 |
| AUT-05 | Genehmigte Prozesse laufen deterministisch | #80, #82, #222 |
| AUT-06 | Abläufe als Code in JavaScript | #80, #81 |
| AUT-07 | Isolierte Ausführung, Daten nur über Werkzeuge | #80, #81 |
| AUT-08 | Code einsehbar, aber nicht im Vordergrund | #80, #81 |
| AUT-09 | Freigabe von Werkzeugen und Abläufen über eine Rolle per MR | #80, #83 |
| AUT-10 | Bei Abweichung anhalten und fragen | #80, #82 |
| AUT-11 | Umkehrbarkeit je Werkzeug | #80, #82 |
| AUT-12 | Nicht umkehrbare Schritte am Anfang bestätigen | #80, #82 |
| STR-01 | Portfolio mit Strategie- und OKR-Management | #97, #98 |
| STR-02 | Organigramm abbilden | #5, #7, #119 |
| STR-03 | Wer setzt Strategie, Maßnahmen und Initiativen | #97, #98 |
| STR-04 | OKR als Strategie-Werkzeug, Maßnahmen durch die AL | #97, #98 |
| STR-05 | Stabsreferate mit eigenen Zielen | #97, #98 |
| STR-06 | Maßnahmen von unten ableiten, Freigabe durch das Dezernat | #97, #98 |
| STR-07 | Agil statt Wasserfall: Kanban und OKR unter einem Dach | #59, #62 |
| STR-08 | Zentraler Check-in-Bericht | #97, #99, #290 |
| STR-09 | Maßnahmen-Darstellung, Work Items nur als Zahl | #97, #99 |
| STR-10 | Kanban-Boards und Roadmap für Teams | #97, #99 |
| FLV-01 | Prozess nach Flight Levels | #100, #101 |
| FLV-02 | Flow Items als Kategorien | #100, #101 |
| FLV-03 | Ebenen grafisch zusammen darstellen | #100, #101 |
| FLV-04 | Flusskarte als Hauptansicht | #100, #101 |
| FLV-05 | Linien zeigen, worin eingezahlt wird | #100, #101 |
| FLV-06 | Nach unten wachsen, nicht zur Seite | #100, #101 |
| FLV-07 | Wie FL2-Aufgaben in FL3 aufgehen | #100, #102 |
| FLV-08 | Zwei Darstellungen umschaltbar | #100, #102 |
| FLV-09 | Gruppierung nach Abteilung konfigurierbar | #100, #102 |
| FLV-10 | Dezernatssicht ohne Epics, Freigabe möglich | #100, #102 |
| FLV-11 | Maßnahmen-Boards selbst anlegen und auflösen | #100, #102 |
| FLV-12 | Methodenwahl: Flight Levels statt Alternativen | [slice decisions](/requirements/slice-decisions.md): the research chose Flight Levels; built in #100 |
| KAD-01 | Kanban-Termine einfach planen | #103, #104 |
| KAD-02 | Plattform bereitet vor und kündigt an, Einladung durch uns | #103, #104 |
| KAD-03 | Termine zusammenlegen | #103, #104 |
| KAD-04 | Klarer Arbeitsfluss für Termine | #103, #104 |
| KAD-05 | Kalenderansicht, auch für Team-Events | #103, #105 |
| KAD-06 | Canvas nur für Reviews, Planung als Formular | #103, #104 |
| KAD-07 | Moderation als Rolle, Teilnehmende ergänzen | #103, #104 |
| KAD-08 | Ankündigung im Raum und per Mail | #5, #14, #40, #41, #103, #104, #152, #283, #324 |
| KAD-09 | Abschätzung und Hinweise aus anderen Teams | #103, #105 |
| KAD-10 | Welche Kanban-Formate es braucht | #103, #104 |
| KAP-01 | Kapazitätsplanung mit Teilzeit und freien Tagen | #59, #60 |
| KAP-02 | Abwesenheiten von Hand nachpflegen | #57, #58 |
| KAP-03 | WIP-Grenzen passen sich an | #59, #61 |
| KAP-04 | Prognose mit Wahrscheinlichkeit | #59, #62 |
| KAP-05 | Puffer legt die AL fest | #59, #60 |
| KAP-06 | „Kapazität zugesagt“ statt „reicht“ | #59, #61 |
| KAP-07 | Kapazitätsdetails nur für die zuständige AL | #59, #60 |
| KPI-01 | DORA- und Service-Kennzahlen leicht verständlich | #106, #107, #370 |
| KPI-02 | Kennzahlen zunächst nur für die AL | #106, #108, #288 |
| KPI-03 | Anbindung von Grafana | #106, #107 |
| KPI-04 | Berichtsrhythmus und Sichtbarkeit | #106, #108, #288, #290, #370 |
| KPI-05 | Freigabe nur durch die AL, nicht erzwingbar | #106, #108, #288, #290, #370 |
| CRM-01 | Organisationen als Stakeholder der Services | #94, #95 |
| CRM-02 | Mit dem Servicekatalog verbunden | #94, #96 |
| CRM-03 | Schnell zu Tickets und Dokumenten | #94, #96 |
| CRM-04 | Absprachen erfassen und am Ticket abrufen | #94, #96 |
| CRM-05 | Schnell ausfüllbar, wenige Pflichtfelder | #94, #95 |
| CRM-06 | Kontaktdaten erst von Hand, dann aus dem Verzeichnis | #94, #95 |
| CRM-07 | Interne Ansprechpersonen ohne Doppelpflege | #94, #96 |
| CRM-08 | Klare Auflistung, wer einen Dienst nutzt | #94, #96 |
| CRM-09 | Arten der Beziehung, Matrix optional | #94, #95 |
| CRM-10 | CRM als Kanban-Format | #103, #104 |
| RCH-01 | Rollen selbst anlegen und vergeben | #5, #9 |
| RCH-02 | Dezernat sieht keine Team-Details | #5, #9, #163, #207, #208, #288, #323, #371 |
| RCH-03 | Stakeholder nur über die Plattform | #5, #8, #291 |
| UX-01 | So einfach wie Businessmap | #5, #15, #25, #26, #188, #192, #284, #285, #286, #295, #320, #325, #326 |
| UX-02 | Hell als Standard, Dunkel per Schalter | #5, #15, #226, #295 |
| UX-03 | Linke Navigation mit Suche und „Mir zugewiesen“ | #5, #15, #286, #295, #325, #326 |
| UX-04 | Nicht zu technisch | #5, #15, #295 |
| UX-05 | Durchgehende, vernetzte Bedienung | #5, #11, #285, #320, #321 |
| UX-06 | Sprache Deutsch | #5, #15 |
| VOR-01 | Design-Runden mit drei Varianten | [map](/requirements/map.md): concept phase, not product |
| VOR-02 | Review-Website mit Dashboard, ohne Neuladen | [map](/requirements/map.md): concept phase, not product |
| VOR-03 | Klickbarer Prototyp | [map](/requirements/map.md): concept phase, not product |
| VOR-04 | Recherche auf Wunsch | [map](/requirements/map.md): concept phase, not product |
| ERP-01 | [ERP scope](/requirements/erp-scope.md) | #54, #55 |
| ERP-02 | [ERP scope](/requirements/erp-scope.md) | #57, #58 |
| ERP-03 | [ERP scope](/requirements/erp-scope.md) | #65, #66 |
| ERP-04 | [ERP scope](/requirements/erp-scope.md) | #63, #64 |
| ERP-05 | [ERP scope](/requirements/erp-scope.md) | #67, #68 |
| ERP-06 | [ERP scope](/requirements/erp-scope.md) | #69, #70 |
| ERP-07 | [ERP scope](/requirements/erp-scope.md) | #54, #55 |
| ORG-01 | [ERP scope](/requirements/erp-scope.md) | #5, #7, #119 |
| GEN-01 | [ERP scope](/requirements/erp-scope.md) | [load target and generality](/log/2026-12-08-load-target-and-generality.md) |
| BRF-01 | [Flexible boards](/requirements/flexible-boards.md) | #219, #224 |
| BRF-02 | [Flexible boards](/requirements/flexible-boards.md) | #220 |
| BRF-03 | [Flexible boards](/requirements/flexible-boards.md) | #219, #220 |
| BRF-04 | [Flexible boards](/requirements/flexible-boards.md) | #219 |
| BRF-05 | [Flexible boards](/requirements/flexible-boards.md) | #221 |
| BRF-06 | [Flexible boards](/requirements/flexible-boards.md) | #222 |
| BRF-07 | [Flexible boards](/requirements/flexible-boards.md) | #223 |
| PIPE-01 | [BI pipelines](/requirements/bi-pipelines.md) | #420, #422 |
| PIPE-02 | [BI pipelines](/requirements/bi-pipelines.md) | #420, #422 |
| PIPE-03 | [BI pipelines](/requirements/bi-pipelines.md) | #420, #421, #424 |
| PIPE-04 | [BI pipelines](/requirements/bi-pipelines.md) | #420, #422 |
| PIPE-05 | [BI pipelines](/requirements/bi-pipelines.md) | #376 |
| PIPE-06 | [BI pipelines](/requirements/bi-pipelines.md) | #376, #423 |
| PIPE-07 | [BI pipelines](/requirements/bi-pipelines.md) | #420 |
| PIPE-08 | [BI pipelines](/requirements/bi-pipelines.md) | #420 |
| PIPE-09 | [BI pipelines](/requirements/bi-pipelines.md) | #420, #421, #376 |
| PIPE-10 | [BI pipelines](/requirements/bi-pipelines.md) | #421, #376 |
| PIPE-11 | [BI pipelines](/requirements/bi-pipelines.md) | #423 |
| PIPE-12 | [BI pipelines](/requirements/bi-pipelines.md) | #422 |
| PIPE-13 | [BI pipelines](/requirements/bi-pipelines.md) | #424 |
| PIPE-14 | [BI pipelines](/requirements/bi-pipelines.md) | #425 |
| PIPE-15 | [BI pipelines](/requirements/bi-pipelines.md) | #766 |
| PIPE-16 | [BI pipelines](/requirements/bi-pipelines.md) | #767 |
| PIPE-17 | [BI pipelines](/requirements/bi-pipelines.md) | #768 |
| PIPE-18 | [BI pipelines](/requirements/bi-pipelines.md) | #769 |
| PIPE-19 | [BI pipelines](/requirements/bi-pipelines.md) | #770 |
| PIPE-20 | [BI pipelines](/requirements/bi-pipelines.md) | #771 |
| CAT-01 | [Software catalog](/requirements/software-catalog.md) | #335, #340 |
| CAT-02 | [Software catalog](/requirements/software-catalog.md) | #335, #336, #337 |
| CAT-03 | [Software catalog](/requirements/software-catalog.md) | #335, #339 |
| CAT-04 | [Software catalog](/requirements/software-catalog.md) | #335, #338, #368 |
| CAT-05 | [Software catalog](/requirements/software-catalog.md) | #335, #336, #337, #341 |
| BI-01 | [BI platform](/requirements/bi-platform.md) | #373, #374, #375, #377 |
| BI-02 | [BI platform](/requirements/bi-platform.md) | #375, #376 |
| BI-03 | [BI platform](/requirements/bi-platform.md) | #376 |
| BI-04 | [BI platform](/requirements/bi-platform.md) | #375, #376, #378 |
| BI-05 | [BI platform](/requirements/bi-platform.md) | #378 |
| BI-06 | [BI platform](/requirements/bi-platform.md) | #370, #376, #412, #413 |
| BI-07 | [BI platform](/requirements/bi-platform.md) | #377, #414 |
| BI-08 | [BI platform](/requirements/bi-platform.md) | #416 |
| BI-09 | [BI platform](/requirements/bi-platform.md) | #411, #412 |
| BI-10 | [BI platform](/requirements/bi-platform.md) | #413 |
| BI-11 | [BI platform](/requirements/bi-platform.md) | #415 |
| BI-12 | [BI platform](/requirements/bi-platform.md) | #414 |
| BI-13 | [BI platform](/requirements/bi-platform.md) | #413, #417 |
| BI-14 | [BI platform](/requirements/bi-platform.md) | #413 |
| BI-15 | [BI platform](/requirements/bi-platform.md) | #415, #416 |
| BI-16 | [BI platform](/requirements/bi-platform.md) | #416 |
| CLS-01 | [Service lifecycle](/requirements/service-lifecycle.md) | #706, #711 |
| CLS-02 | [Service lifecycle](/requirements/service-lifecycle.md) | #707, #711 |
| CLS-03 | [Service lifecycle](/requirements/service-lifecycle.md) | #708, #711 |
| DOC-01 | [Service lifecycle](/requirements/service-lifecycle.md) | #672, #711 |
| DOC-02 | [Service lifecycle](/requirements/service-lifecycle.md) | #673, #711 |
| DOC-03 | [Service lifecycle](/requirements/service-lifecycle.md) | #674, #711 |
| DOC-04 | [Service lifecycle](/requirements/service-lifecycle.md) | #675, #711 |
| DOC-05 | [Service lifecycle](/requirements/service-lifecycle.md) | #676, #711 |
| DOC-06 | [Service lifecycle](/requirements/service-lifecycle.md) | #677, #711 |
| DOC-07 | [Service lifecycle](/requirements/service-lifecycle.md) | #695, #711 |
| DOC-08 | [Service lifecycle](/requirements/service-lifecycle.md) | #696, #711 |
| DOC-09 | [Service lifecycle](/requirements/service-lifecycle.md) | #697, #711 |
| KNW-01 | [Service lifecycle](/requirements/service-lifecycle.md) | #687, #711 |
| KNW-02 | [Service lifecycle](/requirements/service-lifecycle.md) | #688, #711 |
| KNW-03 | [Service lifecycle](/requirements/service-lifecycle.md) | #689, #711 |
| KNW-04 | [Service lifecycle](/requirements/service-lifecycle.md) | #690, #711 |
| KNW-05 | [Service lifecycle](/requirements/service-lifecycle.md) | #691, #711 |
| KNW-06 | [Service lifecycle](/requirements/service-lifecycle.md) | #692, #711 |
| KNW-07 | [Service lifecycle](/requirements/service-lifecycle.md) | #693, #711 |
| KNW-08 | [Service lifecycle](/requirements/service-lifecycle.md) | #694, #711 |
| KNW-09 | [Service lifecycle](/requirements/service-lifecycle.md) | #710, #711 |
| SLC-01 | [Service lifecycle](/requirements/service-lifecycle.md) | #679, #711 |
| SLC-02 | [Service lifecycle](/requirements/service-lifecycle.md) | #680, #711 |
| SLC-03 | [Service lifecycle](/requirements/service-lifecycle.md) | #681, #711 |
| SLC-04 | [Service lifecycle](/requirements/service-lifecycle.md) | #682, #711 |
| SLC-05 | [Service lifecycle](/requirements/service-lifecycle.md) | #683, #711 |
| SLC-06 | [Service lifecycle](/requirements/service-lifecycle.md) | #684, #711 |
| SLC-07 | [Service lifecycle](/requirements/service-lifecycle.md) | #685, #711 |
| SLC-08 | [Service lifecycle](/requirements/service-lifecycle.md) | #686, #711 |
| SLC-09 | [Service lifecycle](/requirements/service-lifecycle.md) | #709, #711 |
| CHT-09 | [Chat agent and chat app](/requirements/chat-agent.md) | #760 |
| CHT-10 | [Chat agent and chat app](/requirements/chat-agent.md) | #761 |
| CHT-11 | [Chat agent and chat app](/requirements/chat-agent.md) | #762 |
