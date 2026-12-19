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
| ANF-01.3 | Traceability from a requirement's sections to work items, merge requests and environments | gap #73 |
| ANF-02.1 | A stakeholder sees per section of a requirement the chain of linked work items, their merge requests and the environments those run on | gap #73 |
| ANF-02.2 | The chain shows every environment configured in the work item's repository, including short-lived ones per merge request | gap #73 |
| ANF-03.1 | A stakeholder sees a requirement's progress also when a step of the chain was set by hand | gap #73 |
| ANF-03.2 | When a requirement's progress reaches a new stage, its stakeholders get a notification without anyone sending it | gap #73 |
| ANF-07.1 | Images in a requirement's sections carry arrows, circles and rectangles with labels, stored as vectors | test |
| ANF-10.1 | A requirement links Penpot designs of our instance with URL, title and preview image; Penpot's content is not synchronised | test |
| ANF-11.1 | Accounts outside the team submit a requirement through a space's open intake; the submission enters the requirement's approval workflow | test |
