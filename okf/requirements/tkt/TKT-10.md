---
type: Requirement
title: "TKT-10 Verteilung von Tickets"
description: "Requirement TKT-10 (tickets) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, tkt, tickets]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 511
x-ulb-origin: source-2026-12-08
x-ulb-system: tickets
x-ulb-aspects: 006d431e1f9ebeab
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# TKT-10 Verteilung von Tickets

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #511.

**Als** Abteilungsleitung **möchte ich**, dass Tickets so verteilt werden: Ein KI-Agent schlägt vor und lernt aus Berichtigungen. Das Service-Team holt sich Tickets selbst (Pull), die AL weist an Teams zu (Push). Personen tragen sich selbst als Bearbeitende ein.
- Begründung: „ki agent als vorschlag mit lerneffekt durch berichtigungen, service team sich selbst holen (pull) und durch AL (push) immer an teams. personen aus service team weisen sich selbst dann als assignees zu.“
- Quelle: R14a.
- Status: entschieden.

## Criteria

- **TKT-10.1** The team pulls the next free ticket
- **TKT-10.2** The department head pushes a ticket to another team
- **TKT-10.3** A person assigns themselves, nobody takes it over
- **TKT-10.4** An AI agent suggests and learns from corrections
