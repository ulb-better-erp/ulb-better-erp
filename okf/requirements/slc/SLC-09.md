---
type: Requirement
title: "SLC-09 Rollen und Stakeholder-Beteiligung je Phase"
description: "Requirement SLC-09 (service-catalog), conversation 2026-12-17: product owner, project management, stakeholders and experts get their tasks per phase; the platform says what is missing."
tags: [requirements, slc, service, roles, stakeholder, project]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 709
x-ulb-origin: conversation
x-ulb-system: service-catalog
x-ulb-aspects: d67081a7233c222d
sources:
  - id: owner-sm
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:13 UTC
    title: "was ist für service management noch wichtig? ..."
  - id: owner-go
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:16 UTC
    title: "ja pack sie mit ein. schaue nach lücken, widersprüchen etc. ..."
  - id: concept
    resource: https://claude.ai/artifact/49tPZEMBYZG835V3gAa9F9
    title: "Konzept Docs as Code und Service-Lebenszyklus (Claude Doc, 2026-12-17)"
---

# SLC-09 Rollen und Stakeholder-Beteiligung je Phase

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> das klingt genau nach unserem service engineering prozess, was einen service von der idee hin zum service begleitet und immer weitere informationen zusammenbringt und die entsprechenden stakeholder abfragt / managed. sehr gerne ist dieser ablauf also auch für stakeholder und projektmanager zu nutzen, mithilfe dessen dann dienste aufgebaut werden. [...]

> baue das konzept sorgfältig in das bestehende system ein. gerne änderst du auch bestheende anforderungen und formulare, um es zu integrieren. mir ist das besonders wichtig, dass das konzept untestützt wird, mit jira und confluence ähnlichen funktionalitäten. [...]

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Product Owner, Projektmanagement oder Stakeholder **möchte ich** in jeder Phase sehen, was meine Aufgabe ist und was für den nächsten Entscheidungspunkt fehlt, **damit** wir Dienste gemeinsam nach dem Service-Engineering-Prozess aufbauen.

## Criteria

The owner's seven criteria, kept as written:

- (.1) A service draft names product owner (required from phase 1), project lead and the expert group of each decision point
- (.2) Ideas can be submitted through the stakeholder portal and become a draft in phase 1 with the submitter as stakeholder; a duplicate hint lists catalog services with similar names
- (.3) From phase 2 the draft links one project (work items space or board); the project shows the draft's phase and the draft shows the project's progress
- (.4) The draft page lists per phase what is missing for the next decision point (mandatory fields, user stories, prototype, arc42, class fields, contracts) and who is to deliver it
- (.5) The product owner can ask stakeholders for feedback on a draft; the request appears in the portal with a deadline and answers are stored on the draft
- (.6) A decision point meeting with the expert group is scheduled through cadences-calendar; its result is the approval of SVC-04
- (.7) The phases are grouped as in the handbook: Service Creation (1), Service Engineering (2, 3), Service Management (4, 5)

Split into one checkable aspect each (rows on [their own acceptance page](/requirements/acceptance-service-roles.md)):

- **SLC-09.1** (.1) A new draft has a product owner, its creator unless the editor names another; the draft page shows them, and taking the product owner away is refused with the field named
- **SLC-09.2** (.1) An editor names the project lead and, per decision point, the expert group; an account the editor may not name is refused like an unknown one
- **SLC-09.3** (.2) A signed-in account without the manage right submits an idea in the portal; it becomes a draft in phase 1 with the submitter as stakeholder, listed on their portal
- **SLC-09.4** (.2) Submitting an idea with a name similar to a service the person may read lists those services; a hidden service never appears
- **SLC-09.5** (.3) An editor links one space to a draft from phase 2 on; in phase 1, and for a second space, it is refused
- **SLC-09.6** (.3) The space page shows the linked draft's phase to whoever may read the draft
- **SLC-09.7** (.3) The draft page shows done and open work items of the linked space to whoever may read the space
- **SLC-09.8** (.4) The draft page lists for the next decision point each missing mandatory field, user story and prototype with the role that delivers it
- **SLC-09.9** (.4) The list also names missing arc42, class fields and contracts
- **SLC-09.10** (.5) The product owner asks named stakeholders for feedback with a deadline; each sees the request with its deadline in the portal
- **SLC-09.11** (.5) A stakeholder answers; the answer is stored on the draft and shown to its editors; anyone else gets 404
- **SLC-09.12** (.6) A decision point meeting with the expert group is scheduled in cadences-calendar and its result is the approval of SVC-04
- **SLC-09.13** (.7) The register and the draft page group the phases as Service Creation (1), Service Engineering (2, 3), Service Management (4, 5)

## Decisions

* **[V]** Roles as in the handbook of service engineering (product owner, expert group, decision makers); project management stays in work items and board (GRD-07).
* **[V]** 2026-12-22: the persons of a draft (product owner, project lead, experts per decision point, stakeholders) are stored beside the record, never in its fields, so the register (SVC-02) stays free of persons; only the draft's own parties command shows them. Experts advise; who approves stays the DACI rule of the approval (SVC-04).
* **[V]** 2026-12-22: an idea lands at an idea intake that the managers of a unit owning services open, like the requirement intake (CLS-02 sight rules apply; a closed or hidden intake answers 404); the draft starts `privat`, and its submitter and stakeholders read a narrow view of it (name, short description, phase, their own requests and answers), never the full record.
* **[V]** 2026-12-22: the "project" is one space, whose board follows it; its progress is the share of work items in a done column. No project entity of its own. Each side shows the other only to whoever may read it.
* **[V]** 2026-12-22: who delivers what is a fixed table for now: mandatory fields and user stories the product owner, prototype and arc42 the project lead, class fields and contracts the owning unit.
* **[V]** 2026-12-22: user stories are the requirements of the project's space, needed from decision point 2; the prototype is a Penpot design linked to one of them, needed from decision point 3. The list shows only what is missing, never a title of the space, and leaves user stories and prototype out for a reader who does not see the space; a requirement flagged "möglicherweise V4" or classed V3 does not count. A draft's project is a space of the draft's unit or a unit below it, where the catalog is on; its editors link and unlink it. Progress follows the board's own placement (a closed work item is done). Progress, user stories and prototype are counts that the board, requirements and Penpot bundles give through a hook, so the catalog depends on none of them; a bundle that is off counts as missing (progress: not shown). The list does not block the decision point; the approval decides.
* **[V]** 2026-12-22: the portal offers a hook that the service catalog registers into, so the portal gets no new dependency.
* **[V]** 2026-12-22: one intake per unit; whoever opens it becomes product owner of each idea. Who submitted an idea turned to that unit, so its editors see them as stakeholder even where RCH-02 would hide them; other readers see only persons they see. At most 20 ideas of one person and 100 per intake wait in phase 1 at once, so ideas never fill the catalog for the teams; being asked for feedback does not count. The portal shows the name the opener gave the intake, never the unit's own name, as at the requirement intake. An intake whose unit no longer owns services, or whose opener no longer manages it or is disabled, takes no idea until a manager opens it again. A name counts as similar when both share a word of four letters or more, or one name holds the other.
* **[V]** 2026-12-22: feedback: only the product owner asks, in any phase until the service is retired; they ask 1 to 30 active persons they see, an editor also the draft's stakeholders; each person asked becomes a stakeholder, but the question is no idea of theirs. A deadline is a day from today to a year ahead and ends with that day in Europe/Berlin; a later answer replaces the earlier one. At most 20 open questions per draft. The editors read every answer by name; a product owner who is no editor reads all answers but names only persons they see (RCH-02). A question about a flagged draft or hidden unit leaves the portal. Answers carry no control, direction or invisible characters. Answers stay V2 like the draft.
* **[V]** 2026-12-22: SLC-09.9 waits for arc42 (DOC-01 #672) and contracts (SLC-06 #684); SLC-09.12 waits for the calendar (#103). Slices: 1 = roles and phase groups (.1, .2, .13); 2 = ideas and duplicate hint (.3, .4); 3 = project link and missing list (.5 to .8); 4 = feedback (.10, .11).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
