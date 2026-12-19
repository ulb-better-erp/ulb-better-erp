---
type: Requirement
title: "KPI-02 Kennzahlen zunächst nur für die AL"
description: "Requirement KPI-02 (metrics-reports) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, kpi, metrics-reports]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 566
x-ulb-origin: source-2026-12-08
x-ulb-system: metrics-reports
x-ulb-aspects: bf25119902b5d41a
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# KPI-02 Kennzahlen zunächst nur für die AL

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #566.

**Als** Abteilungsleitung **möchte ich** die Kennzahlen zunächst nur selbst sehen. Ob sie offen werden sollen, soll sich an Accelerate und DORA orientieren.
- Begründung: „erstmal nur AL, aber will man es offen setzen? was sagen die accelerate und DORA erhebungen dazu? will man es transparent machen, wenns hilft?“
- Quelle: R13a.
- Status: teilweise offen. Meine Recherche spricht für Transparenz für alle am Service Beteiligten, ohne Vergleiche zwischen Teams. Entschieden hast du das nicht.

## Criteria

- **KPI-02.1** A service's metrics show only to holders of the view key on its owning team (the department head by default) who are cleared for its data class; others get 404 alike for hidden and missing
- **KPI-02.2** GitLab's own analytics cannot show the numbers past the release: exposing GitLab roles are listed to the department head
