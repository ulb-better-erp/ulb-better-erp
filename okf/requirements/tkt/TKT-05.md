---
type: Requirement
title: "TKT-05 Textbausteine, Notizen, Fristen und Status"
description: "Requirement TKT-05 (tickets) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, tkt, tickets]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 506
x-ulb-origin: source-2026-12-08
x-ulb-system: tickets
x-ulb-aspects: f6974afce9f2f3cd
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# TKT-05 Textbausteine, Notizen, Fristen und Status

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #506.

**Als** Service-Team **möchte ich** Textbausteine und interne Notizen nutzen. Fristen kommen aus einer SLA (mit weiteren Bedingungen) oder werden von Hand gesetzt. Den Status setze ich selbst.
- Begründung: „auch die textbausteine und die notizen. fristen etc. sollten entweder via zu vergebender SLA (und weitere bedingungen) oder selbst gesetzt werden … und auch der status sollte selbst gesetzt werden können“.
- Quelle: R10a.
- Status: entschieden.

## Criteria

- **TKT-05.1** Text blocks with placeholders are filled in for a ticket
- **TKT-05.2** Internal notes never reach the requester
- **TKT-05.3** The team sets a deadline by hand, which wins over the SLA's
- **TKT-05.4** The SLA sets the deadline
- **TKT-05.5** The team sets the status by hand
