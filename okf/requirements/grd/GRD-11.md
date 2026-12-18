---
type: Requirement
title: "GRD-11 Ein Service gehört genau einem Team"
description: "Requirement GRD-11 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 445
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: d044474bd7ba55c8
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-11 Ein Service gehört genau einem Team

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #445.

**Als** Abteilungsleitung **möchte ich**, dass ein Service von genau einem Team entwickelt und betrieben wird. Bräuchte er zwei Teams, wird er geteilt und über eine API oder andere Austauschformen verbunden.
- Begründung: Wir folgen den Team Topologies, „dienste nicht zwischen teams zu entwickeln und zu betreiben“.
- Quelle: R15a.
- Status: entschieden. Offen ist, ob Betrieb ein Plattform-Team ist (siehe Offene Fragen).

## Criteria

- **GRD-11.1** A service is owned by exactly one team
