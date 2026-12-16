---
type: log-entry
date: 2026-12-15T22:00
kind: Feature
---

First slice of bundle sla-workflows (#47): one central catalog of request
categories, each with its flow and SLA, edited by a role on the root unit;
deadlines counted in service hours with holidays on the wall clock of
Europe/Berlin; the team sets a ticket's category, which sets its SLA
deadline and picks the flow it starts on through the new workflows hook
`WorkflowChooser` **[V]** ([SLA workflows](/architecture/sla-workflows.md)).
