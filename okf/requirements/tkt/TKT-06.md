---
type: Requirement
title: "TKT-06 Rückmeldungen konfigurierbar"
description: "Requirement TKT-06 (tickets) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, tkt, tickets]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 507
x-ulb-origin: source-2026-12-08
x-ulb-system: tickets
x-ulb-aspects: f698cb2433cfefaf
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# TKT-06 Rückmeldungen konfigurierbar

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #507.

**Als** Service-Team **möchte ich** einstellen, welche Statuswechsel eine Rückmeldung an Anfragende auslösen, egal ob von Hand oder durch das Work Item. Das geschieht in einem einfachen Workflow-Status-Werkzeug.
- Begründung: „das sollte konfigurierbar sein, je nachdem wie der status geändert wird oder ob ein work item den status ändert. leicht konfigurierbar mit einem workflow status tool“.
- Quelle: R10b.
- Status: entschieden.

## Criteria

- **TKT-06.1** A transition is configured with a feedback text that is mailed to the requester
- **TKT-06.2** The same feedback when another bundle moves the document
