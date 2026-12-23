---
type: Requirement
title: "KPI-03 Anbindung von Grafana"
description: "Requirement KPI-03 (metrics-reports) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, kpi, metrics-reports]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 567
x-ulb-origin: source-2026-12-08
x-ulb-system: metrics-reports
x-ulb-aspects: 2ef2fd7052a2d872
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# KPI-03 Anbindung von Grafana

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #567.

**Als** Abteilungsleitung **möchte ich** unsere Analysen (Grafana, Prometheus, check_mk, Loki) über die API von Grafana in die Plattform holen.
- Begründung: „wir nutzen grafana, prometheus, check_mk und loki für die ganzen analysen. können wir das via API anschließen über grafana, damit wir das so schön hinkriegen und integriert?“
- Quelle: R13b.
- Status: entschieden.

## Criteria

- **KPI-03.1** Availability and response time of a service come from Grafana's API through the operator's queries, with only the service's plain name put in; a failed read keeps the last values and says why
