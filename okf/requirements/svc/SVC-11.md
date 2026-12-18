---
type: Requirement
title: "SVC-11 Kennzahlen am Service nur für bestimmte Rollen"
description: "Requirement SVC-11 (service-catalog) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, svc, service-catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 501
x-ulb-origin: source-2026-12-08
x-ulb-system: service-catalog
x-ulb-aspects: b64f3236dd119e05
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# SVC-11 Kennzahlen am Service nur für bestimmte Rollen

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #501.

**Als** Abteilungsleitung **möchte ich**, dass die Kennzahlen am Service (Gesundheit) nur bestimmte Rollen sehen. Gezeigt werden sie gezielt, z. B. per Bildschirmfreigabe.
- Begründung: „nein, das haben nur bestimmte rollen einsicht. und das zeigen wird nur speziell gemacht, durch bildschirmfreigabe oder sowas“.
- Quelle: R13b.
- Status: entschieden.

---

## Criteria

- **SVC-11.1** A health metric is on target only on the good side of its target, and says so in words
- **SVC-11.2** Only holders of service_catalog.health on the unit that looks after the service see its metrics; recording needs that key and service_catalog.manage
- **SVC-11.3** No other read of the catalog (register, record, page, search) carries a metric
- **SVC-11.4** The page writes values and targets the German way
- **SVC-11.5** The page shows the metrics only when asked for (screen sharing on purpose)
