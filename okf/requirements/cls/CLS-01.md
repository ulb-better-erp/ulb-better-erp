---
type: Requirement
title: "CLS-01 Klassengruppen je Dienst: Daten, Code, Kennzahlen, Doku"
description: "Requirement CLS-01 (software-catalog), conversation 2026-12-17: each service carries a confidentiality class per group data, code, KPIs and docs."
tags: [requirements, cls, confidentiality, kpi, catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 706
x-ulb-origin: conversation
x-ulb-system: software-catalog
x-ulb-aspects: 6f17029a216fee6f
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

- **CLS-01.1** An editor sets a fourth class field `confidentiality_kpi` (governs `kpi`) of a catalog entity to V1, V2 or V3; the platform stores it and refuses V4; a save without it takes the data class
- **CLS-01.2** A service saved before the KPI group existed reads with its data class as its KPI class
- **CLS-01.3** A person sees the metrics of a service (metrics reports, on page, REST and MCP) when their clearance reaches the service's KPI class, even if it does not reach the data class
- **CLS-01.4** A person cleared for the KPI class but not the data class of a BI dataset's sources gets only aggregates whose every group holds at least the configured minimum of rows (default 5); smaller groups and unaggregated rows are left out
- **CLS-01.5** The service page shows the four class groups data, code, KPIs and docs side by side
- **CLS-01.6** The catalog list shows the four class groups of each entry
- **CLS-01.7** A change of a class group from or to V3 takes effect only after a second person with the key approves it; until then the old value applies
- **CLS-01.8** A further class field added to the definition appears in the form, REST, MCP and on the service page without a code change

## Decisions

* **[E]** Owner 2026-12-17 14:11 UTC: classes grouped by data, code, KPIs and docs, for an AI-native platform.
* **[V]** Extends CAT-04 and #338 (data, code, docs) by the KPI group; existing values copy the data class into the KPI class by migration.
* **[V]** 2026-12-20, split into one criterion per aspect when the slice started: the class report of the original CLS-01.4 belongs to DOC-05 (#676) and the mirror into the repository to DOC-04 (#675), so they are criteria there, not here. Metrics reports (DORA) are counted from GitLab's delivery data, not from the service's data rows, so the KPI class governs them without the group minimum; the minimum (CLS-01.4) applies where an aggregate is computed over the service's data, the gold datasets of the BI platform.
* **[V]** Four eyes from V3 on (CLS-01.7): below V3 the editor's key is enough, as before. Changed 2026-12-20 while building: a request waits in its own table `catalog_class_requests` (classes only; the other fields apply at once) and a second holder of `software_catalog.manage` approves it, the requester may withdraw it. The approvals bundle (#44) was not used, since its rules are set per department and would have blocked a catalog without them.
* **[V]** 2026-12-20: the group minimum of CLS-01.4 counts rows of the gold table (`HAVING COUNT(*)`), default 5, configurable by `ULB_BI_MIN_GROUP_ROWS`, never below 2. Open risk, not covered by the criterion: differences of two allowed queries and `min`/`max` measures can still reveal a small group.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
