---
type: Requirement
title: "SVC-03 Entscheidungspunkte über Unterspalten"
description: "Requirement SVC-03 (service-catalog) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, svc, service-catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 493
x-ulb-origin: source-2026-12-08
x-ulb-system: service-catalog
x-ulb-aspects: 905d07b35eaf85de
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# SVC-03 Entscheidungspunkte über Unterspalten

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #493.

**Als** Product Owner **möchte ich**, dass jede Phase Unterspalten hat (in Arbeit / bereit). Liegt eine Karte in „bereit“, steht der Entscheidungspunkt an.
- Begründung: Antwort auf „Eigene Spalten oder Markierung?“: Unterspalten wie im Kanban-Buch.
- Quelle: R5a.
- Status: entschieden.

## Criteria

- **SVC-03.1** Every phase before the last has the sub-columns "in Arbeit" and "bereit"; "bereit" raises its decision point
- **SVC-03.2** Only a draft holding every field its decision point needs is marked ready, by a manager, and stays filled while ready
- **SVC-03.3** A ready draft goes back to work and its approvals so far are withdrawn
- **SVC-03.4** The register is a board of the phases and their sub-columns; a ready draft shows its approvals
