---
type: Requirements Acceptance
title: Acceptance criteria of the SLA workflows
description: The ticket criteria of categories, flows and SLAs (TKT-05.4, TKT-07, TKT-08) with their release scope; kept apart from the main acceptance page.
tags: [requirements, release, tests, acceptance, tickets, sla]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T22:50:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The design is on
[SLA workflows](/architecture/sla-workflows.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| TKT-05.4 | The SLA sets the deadline, counted in service hours with holidays and summer time | test |
| TKT-07.1 | A category names its flow and its SLA | gap #783 |
| TKT-07.2 | A ticket's category picks the flow it starts on (a guest's VPN access without the test step) | gap #783 |
| TKT-07.3 | The team sets a ticket's category on its page; the requester never reads it | test |
| TKT-08.1 | One central catalog that only holders of its role on the root unit edit; everyone reads it | test |
| TKT-08.2 | The catalog's form reads service hours and holidays as people type them | gap #783 |
| TKT-08.3 | The catalog page adds, changes and removes categories | gap #783 |
