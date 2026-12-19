---
type: Requirement
title: "CLS-01 Klassengruppen je Dienst: Daten, Code, Kennzahlen, Doku"
description: "Requirement CLS-01 (software-catalog), conversation 2026-12-17: each service carries a confidentiality class per group data, code, KPIs and docs."
tags: [requirements, cls, confidentiality, kpi, catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 706
x-ulb-origin: conversation
x-ulb-system: software-catalog
x-ulb-aspects: open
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

# CLS-01 Klassengruppen je Dienst: Daten, Code, Kennzahlen, Doku

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> für eine ki native plattform, wie wir sie hier bauen, sollten wir die vertrauensklassen eben auch nach daten, code und kennzahlen, sowie doku, gruppieren und in iesem konzept berückschtigen. denn diese dinge werden ja schließlich auch irgendwie hier auftauchen.

> wichtig hierbei ist, dass code vertraulichkeitsklasse v1 haben kann, aber die daten die man bei den anforderungen erwähnt v3. dieses außeinanderdröseln ist wichtig, ob mir ein ki agent helfen darf oder nciht. bei v1 im code ja in gitlab repo, aber eben in erp nicht etc.

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Informationssicherheit **möchte ich** je Dienst getrennte Vertraulichkeitsklassen für Daten, Code, Kennzahlen und Doku, **damit** eine KI-native Plattform für jede Art von Inhalt richtig entscheidet.

## Criteria

- **CLS-01.1** The catalog metadata bundles a fourth class field `confidentiality_kpi` (governs `kpi`) beside data, code and docs; values V1 to V3, V4 refused, required
- **CLS-01.2** A KPI or gold table that belongs to a service is shown and handed to models by the KPI class; without its own value the KPI class is the data class
- **CLS-01.3** A KPI class below the data class is allowed only for aggregates whose every group holds at least a configured minimum of rows (default 5); otherwise the KPI takes the data class
- **CLS-01.4** The service page, the catalog list and the class report (DOC-05) show all four groups side by side; a change of any group goes through the four-eyes approval from V3 on and is mirrored by DOC-04
- **CLS-01.5** Groups stay data of the DocType definition: a further group can be added without code

## Decisions

* **[E]** Owner 2026-12-17 14:11 UTC: classes grouped by data, code, KPIs and docs, for an AI-native platform.
* **[V]** Extends CAT-04 and #338 (data, code, docs) by the KPI group; existing values copy the data class into the KPI class by migration.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
