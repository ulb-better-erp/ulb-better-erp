---
type: Requirement
title: "TKT-01 Ticketsystem statt OTRS"
description: "Requirement TKT-01 (tickets) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, tkt, tickets]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 502
x-ulb-origin: source-2026-12-08
x-ulb-system: tickets
x-ulb-aspects: 705806e7d82856a8
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# TKT-01 Ticketsystem statt OTRS

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #502.

**Als** Service-Team **möchte ich** ein Ticketsystem in der Plattform, das Service- und Projektmanagement verbindet und automatische Rückmeldungen gibt, als Ersatz für OTRS.
- Begründung: „aktuell nutzen wir zwar otrs, aber das ist nicht nur veraltet sondern auch nicht gut nutzbar, auch nicht via api“.
- Quelle: Chat.
- Status: entschieden. Ob GitLab Service Desk oder Zammad im Hintergrund läuft, ist offen.

## Criteria

- **TKT-01.1** Tickets live in the platform's own store
- **TKT-01.2** Status changes give automatic feedback to the requester
- **TKT-01.3** A ticket leads to work items (project management)
