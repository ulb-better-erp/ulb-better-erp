---
type: Requirements
title: Flexible Kanban boards
description: Owner requirement of 2026-12-09 - boards over any field of a work item or DocType, automatic and manual columns, drag runs workflows, free swimlanes; design [D] and slices.
tags: [requirements, board, kanban, workflows, doctypes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T13:40:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Messages of the owner in the project, 2026-12-09 13:18 and 13:21 UTC
  - id: jira-transition
    resource: https://confluence.atlassian.com/jirasoftwareserver/transitioning-an-issue-938845575.html
    title: Jira Software, transitioning an issue
  - id: openproject-boards
    resource: https://www.openproject.org/docs/user-guide/agile-boards/
    title: OpenProject, boards for agile project management
---

# Requirements

Source of every **[E]**: [owner], 2026-12-09, quoted in German. The owner
answered five questions at 13:21 UTC; the answer to each is quoted next to
the requirement it settles.

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| BRF-01 | Columns of a Kanban board can come from any field of a work item or a DocType, including custom fields, people, dates and number ranges, and from a combination of fields such as status + team: "Ich will kanban Boards nach allen Eigenschaften eines work items oder doctypes erstellen lassen können" (13:18); question 1 "jedes Feld, auch Kombinationen": "ja" (13:21). | [E] | - |
| BRF-02 | Dragging a card into a column changes the field value(s) of that column: "das ziehen verändert das Feld" (13:21). | [E] | - |
| BRF-03 | A board shows either all options of the field as columns or a manually chosen subset; with a subset, dragging sets only those values: "Mit manuell war gemeint das ich nicht immer alle Optionen für das Feld in den Spalten haben muss, aber kann. Wenn ich manuell Optionen hinzufüge, dann ändert das ziehen die Felder in nur diese Werte" (13:21). | [E] | - |
| BRF-04 | When a field gets a value through other automations, or the field gets a new option, a new column is added: "Aber eben auch wenn das Feld durch andere Automatismen aktualisiert wird oder eben neue Optionen für das Feld hinkommen, wird eine neue Spalte hinzugefügt" (13:21). | [E] | Whether this also holds for a board with a manual subset: [D] below |
| BRF-05 | Rule columns: a column defined by a filter rule (e.g. "fällig < 7 Tage") sorts cards in by itself: question 3 answered "3 auch" (13:21). | [E] | - |
| BRF-06 | Dragging a card runs a workflow transition like in Jira, with the check whether the transition is allowed, and can start flow automation: "4. Auf jeden Fall wie in jira" (13:21); "Ich will hier maximale Flexibilität für die flows haben" (13:18). | [E] | - |
| BRF-07 | Swimlanes are chosen as freely as columns (any field, combinations) and can be merged as in the requirements file (BRD-01): "5 ja und auch wie in den Anforderungen auch zusammengefasst werden können" (13:21). | [E] | [D] "zusammengefasst" read as merged cells (BRD-01); collapsing a lane is added too, so the other reading is covered |

Contrast named by the owner: OpenProject offers only fixed board kinds
("Bei Openproject kann ich nur vorgegebene Dinge nutzen"). **[U]** From the
OpenProject docs [openproject-boards], not checked in depth: a basic board
with free lists, and action boards by status, assignee, version, subproject
and parent-child. In Jira [jira-transition] columns map to statuses only;
dropping a card runs the transition to the target status, shows the
transition screen if one is set, and lets the user pick when several
transitions lead there. BRF-01 to BRF-07 go beyond both.

# Design **[D]**

Decided by Claude under the owner's delegation of 2026-12-08 16:49 UTC;
overridable. Owner of the bundle page: board, [bundles](/architecture/bundles.md).

## Board definition

* A board is data: a **source** (work items of a space, or one DocType), an
  optional filter, a **column axis**, an optional **lane axis**, WIP limits
  (BRD-04) and merged cells (BRD-01). Definitions are versioned like
  workflows; REST and MCP have the same commands as the UI.
* An **axis** is one field or an ordered tuple of fields (BRF-01, BRF-07).
  Lanes and columns use the same axis type, so every rule below holds for
  both.
* An axis has a **mode**: `all` (every option of the field, BRF-03) or
  `manual` (a chosen subset, BRF-03); plus any number of **rule columns**
  (BRF-05) in a fixed order.
* Fields are read through a field catalogue that work items (overlay custom
  fields, Q8) and the doctype-engine register in the registry. The board
  crate does not depend on the doctype-engine or workflows crates; it calls
  ports that those bundles register (self-registration, [patterns](/architecture/patterns.md)).

## Columns from values

* **Option fields** (select, status, labels, team, person, link): one column
  per value, plus a column "Ohne Wert" for empty values.
* **Multi-value fields** (labels, several assignees): a card stands in every
  column of a value it has, marked as shown more than once. Dragging from
  column A to column B replaces A by B and keeps the other values.
* **Tuples** (status + team): in mode `all` only tuples that occur in the
  data or were added by hand become columns, never the full cross product.
  A drop sets every field of the tuple in one change.
* **Dates and numbers** have no options; they are axes only through rule
  columns (ranges such as "diese Woche", "1-5 Story Points").
* **Limit:** at most 100 columns and 100 lanes per board. Reason: the board
  must stay inside the latency budget (Q4, p95 read < 300 ms) at 2,000
  users; a definition beyond the limit is refused with the reason.

## New values (BRF-04)

* Mode `all`: a new option of the field, or a value written by an
  automation, a workflow, GitLab sync or another user, adds its column at
  once; no card is ever hidden.
* Mode `manual`: a card whose value is outside the subset is not hidden
  either. It lands in a column added for that value, marked "nicht
  ausgewählt". Such a column is not a drop target until the board owner
  adopts it into the subset; dragging still sets only the chosen values
  (BRF-03). Reason: the owner's sentence after "Aber" asks for the new
  column without naming the mode; hiding cards would break the board as a
  view of all work. **Overridable**: if the owner meant mode `all` only,
  the marked columns become a switch per board.

## Rule columns (BRF-05)

* A rule column has a filter (same filter language as the board filter) and
  an optional **drop action**: the values to set when a card is dropped
  there (e.g. "Priorität = hoch"). Without a drop action the column refuses
  drops with the reason "Regelspalte ohne Zielwert".
* A card matching several rule columns stands in the first one in board
  order; cards matching none fall through to the value columns, or to
  "Sonstige" when the axis has rule columns only. Deterministic, so tests
  and two users see the same board.
* Time-based rules ("fällig < 7 Tage") are evaluated on read with the
  server's clock in the board's time zone; tests inject the clock.

## Drag runs the workflow (BRF-06)

* If the dropped field is the workflow state of the item (work-item status,
  DocType workflow), the drop is a **transition request** to the workflows
  bundle, not a field write. The server checks roles, conditions and
  validators; a refused drop snaps the card back and shows the reason.
* Several transitions to the target: the user picks one, as in Jira. A
  transition with a screen opens it; cancelling the screen cancels the move.
* Columns that no allowed transition reaches are shown greyed while
  dragging (computed by the server for the dragged card).
* Post-functions run as defined in the workflow, including an approved
  flow of the automation bundle (AUT-05) or a webhook (INT-04). Every drop
  also emits the event `board.card_moved` (source, item, field, old, new,
  board), which flows can use as a trigger.
* A drop that changes a non-workflow field is a normal field write with the
  field's write right. Fields stored in GitLab (Q1) go out through the
  outbox ([outbox](/architecture/outbox.md)).

## Rights, classes, concurrency

* The board shows only items and fields the viewer may read; a column of a
  value the viewer may not read is not shown and not counted (no leak by
  counts). A V3 field or V3 DocType can only be an axis on a board in zone V3
  ([zones](/architecture/zones.md)).
* A drop carries the version of the item it was based on; a stale version
  is refused and the board reloads the card (two users dragging the same
  card, [concurrency](/ai-control/concurrency.md)).
* WIP limits (BRD-04) count per column and per merged cell; a drop over
  the limit is refused like an illegal transition.

# Slices

One GitHub issue per slice, sub-issues of the board bundle (#25). The base
board (#26) and merged cells (#27) stay as they are; the slices build on
them.

| Slice | Requirements | Blocked by |
|---|---|---|
| #219 Columns from any field (axis model, modes, field catalogue, new-value columns) | BRF-01, BRF-03, BRF-04 | #26 |
| #220 Drag sets field values (single, multi-value, tuples, rights, versions, GitLab via outbox) | BRF-02, BRF-03 | #219 |
| #221 Rule columns with drop actions | BRF-05 | #219 |
| #222 Drag runs workflow transitions and starts flows | BRF-06 | #220, workflows #38 |
| #223 Swimlanes from any field, collapse, merged with BRD-01 | BRF-07 | #219, #27 |
| #224 DocTypes as board source | BRF-01 | #219, doctype-engine #55 |
