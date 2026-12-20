---
type: Requirements Acceptance
title: Acceptance criteria of requirements management
description: The ANF requirements of the requirements bundles split into testable criteria with their release scope; kept apart from the main acceptance page so feature lanes do not edit one shared list.
tags: [requirements, release, tests, acceptance, requirements-management]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T19:10:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The design is on
[requirements](/architecture/requirements.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| ANF-01.1 | A requirement is numbered sections in versions that never change; each version names what it added, changed or removed | test |
| ANF-01.2 | Approvals are given to a version; the workflow records the released version, a newer version waits for its own | test |
| ANF-01.3 | Traceability from a requirement's sections to work items, merge requests and environments | test |
| ANF-02.1 | A stakeholder sees per section of a requirement the chain of linked work items, their merge requests and the environments those run on | test |
| ANF-02.2 | The chain shows every environment configured in the work item's repository, including short-lived ones per merge request | test |
| ANF-03.1 | A stakeholder sees a requirement's progress also when a step of the chain was set by hand | test |
| ANF-03.2 | When a requirement's progress reaches a new stage, its stakeholders get a notification without anyone sending it | test |
| ANF-07.1 | Images in a requirement's sections carry arrows, circles and rectangles with labels, stored as vectors | test |
| ANF-10.1 | A requirement links Penpot designs of our instance with URL, title and preview image; Penpot's content is not synchronised | test |
| ANF-11.1 | Accounts outside the team submit a requirement through a space's open intake; the submission enters the requirement's approval workflow | test |
| STK-01.1 | A stakeholder who submitted a requirement gets a mail with the new stage when a section of it reaches another stage | test |
| STK-01.2 | A stakeholder sees for each section the environment where its current state can be looked at, with its link | gap #76 |
| STK-02.1 | A stakeholder opens an own page that lists the requirements they submitted or are named stakeholder of, each with the stage of its sections | gap #76 |
| STK-02.2 | The stakeholder page shows no ticket, board or work item, neither as a link, a badge nor a count | gap #76 |
| STK-02.3 | An account of kind stakeholder outside the team cannot open the team's boards, tickets or work items, through the web and through MCP | gap #76 |
| STK-04.1 | A stakeholder reads each section's stage as one of the plain words Eingereicht, Freigegeben, In Umsetzung, Auf Test, Live | test |
| STK-04.2 | A released section without a linked work item, while other sections of the requirement are under way, shows "Stand unvollständig" to stakeholders instead of a guessed stage | test |
| STK-05.1 | A product owner named on a requirement finds it on the same page as stakeholders, with the stage of its sections and without its work items | gap #76 |
