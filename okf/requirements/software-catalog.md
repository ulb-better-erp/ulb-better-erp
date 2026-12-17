---
type: Requirements
title: Software catalog of 2026-12-11
description: The owner's request for a Backstage-like catalog - documentation from GitLab repositories, catalog-info.yaml, editing as merge requests, DocType metadata, views.
tags: [requirements, catalog, backstage, gitlab, techdocs, doctypes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-11T16:00:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-11 15:37 UTC
  - id: descriptor
    resource: https://github.com/backstage/backstage/blob/master/docs/features/software-catalog/descriptor-format.md
    title: Backstage, descriptor format of catalog entities (read 2026-12-11)
  - id: techdocs
    resource: https://github.com/backstage/backstage/blob/master/docs/features/techdocs/how-to-guides.md
    title: Backstage TechDocs, techdocs-ref annotation (read 2026-12-11)
---

# Requirements

Source of every **[E]**: [owner], 2026-12-11 15:37 UTC, quoted in German.
The owner's whole message: "kriegen wir es hin, dass wir ähnlich wie
backstage von spotify webseiten via gitlab integrieren können als
dokumentationsseiten? und das wir dieselbe yaml spezifikation nutzen, um
dienste und abhängigkeiten zu dokumentieren? oder besser noch: ich kann das
via oberfläche beschreiben und dann entsteht diese spezifikation genau so
als MR im gitlab in dem entsprechenden, hinterlegten repo vom dienst, den
ich dann noch zusätzliche infos via doctype hinterlegen kann wie
vertrauensklasse, betreuendes team, stakeholder etc.? [...] Auch das man
das dann darstellt."

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| CAT-01 | Documentation from GitLab repositories as documentation pages, like Backstage TechDocs: "webseiten via gitlab integrieren können als dokumentationsseiten" | [E] | Prebuilt sites (GitLab Pages): [V] linked out, #340 |
| CAT-02 | The same YAML specification as Backstage ([descriptor]) describes services and dependencies: "dieselbe yaml spezifikation nutzen, um dienste und abhängigkeiten zu dokumentieren" | [E] | - |
| CAT-03 | A service is described in the platform's UI and the specification arises "genau so als MR im gitlab in dem entsprechenden, hinterlegten repo vom dienst" | [E] | Commits in the user's own name [U], #339 |
| CAT-04 | Extra information via DocType, "wie vertrauensklasse, betreuendes team, stakeholder etc." | [E] | [E] Peter 2026-12-13: Vertraulichkeitsklasse (V1..V4), given separately for data, software code and documentation of each service, #338; extended 2026-12-17 by a fourth group, KPIs (Kennzahlen), [CLS-01](/requirements/cls/CLS-01.md) |
| CAT-05 | Catalog and dependencies are shown: "Auch das man das dann darstellt." | [E] | - |

# Relation to the service catalog (SVC)

SVC-01..11 ([map](/requirements/map.md)) describe the service core data set
2.4 and the service engineering process for the library's services. CAT
describes the software behind them in Backstage's format. They are two
bundles **[V]**: see [software catalog](/architecture/software-catalog.md).
