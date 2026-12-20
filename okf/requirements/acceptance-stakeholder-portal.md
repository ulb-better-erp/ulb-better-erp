---
type: Requirements Acceptance
title: Acceptance criteria of the stakeholder portal
description: The STK requirements (stakeholder portal) split into testable criteria with their release scope; a page of its own so the portal's slices do not edit the requirements page.
tags: [requirements, release, tests, acceptance, stakeholder-portal]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T03:30:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The design is on
[requirements](/architecture/requirements.md), section "Stakeholder portal".

| Criterion | What is checked | Release 1 |
|---|---|---|
| STK-01.1 | A stakeholder who submitted a requirement gets a mail with the new stage when a section of it reaches another stage | test |
| STK-01.2 | A stakeholder sees for each section the environment where its current state can be looked at, with its link | gap #76 |
| STK-02.1 | A stakeholder opens an own page that lists the requirements they submitted or are named stakeholder of, each with the stage of its sections | gap #76 |
| STK-02.2 | The stakeholder page shows no ticket, board or work item, neither as a link, a badge nor a count | gap #76 |
| STK-02.3 | An account of kind stakeholder outside the team cannot open the team's boards, tickets or work items, through the web and through MCP | gap #76 |
| STK-04.1 | A stakeholder reads each section's stage as one of the plain words Eingereicht, Freigegeben, In Umsetzung, Auf Test, Live | test |
| STK-04.2 | A released section without a linked work item, while other sections of the requirement are under way, shows "Stand unvollständig" to stakeholders instead of a guessed stage | test |
| STK-05.1 | A product owner named on a requirement finds it on the same page as stakeholders, with the stage of its sections and without its work items | gap #76 |
