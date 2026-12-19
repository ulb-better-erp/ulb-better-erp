---
type: Requirement
title: "KPI-01 DORA- und Service-Kennzahlen leicht verständlich"
description: "Requirement KPI-01 (metrics-reports) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, kpi, metrics-reports]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 565
x-ulb-origin: source-2026-12-08
x-ulb-system: metrics-reports
x-ulb-aspects: 98d3c4be0ebc3f9a
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# KPI-01 DORA- und Service-Kennzahlen leicht verständlich

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #565.

**Als** Abteilungsleitung **möchte ich** DORA- und weitere Service-Kennzahlen leicht verständlich sehen. GitLab liefert dafür vermutlich schon einiges.
- Begründung: „kriegen wir es noch hin die statistik für DORA und weiteren service metriken irgendwo leicht verständlich darzustellen? gitlab hat da ja sicher schon einiges“.
- Quelle: R11a.
- Status: entschieden.

## Criteria

- **KPI-01.1** The four DORA keys of a service come from GitLab's production deployments, the merge requests they shipped and the incidents of its linked projects, as GitLab defines them
- **KPI-01.2** Each key reads in plain words (a cadence, a duration in minutes, hours or days) with the count it rests on; a key without data says so
- **KPI-01.3** Service metrics beyond DORA (availability, response time) are shown beside them
