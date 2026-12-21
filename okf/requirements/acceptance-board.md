---
type: Requirements Acceptance
title: Acceptance criteria of the board
description: The board requirements (BRD board rows, BRF flexible boards) split into testable criteria; kept apart from the main acceptance page so board slices do not edit one shared list.
tags: [requirements, release, tests, acceptance, board]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T19:10:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The board keeps its rows here,
because the main page had become a list most pull requests edited
(shared-files check, okf/architecture/patterns.md). The board's design is
on [Board](/architecture/board.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| BRD-01.1 | A board has lanes (swimlanes) set up by its managers; fields merge into cells horizontally (one lane over several columns) and vertically (one column over several lanes), not over open and done columns together | gap #27 |
| BRD-01.2 | A merged cell has its own WIP limit; its cards stand in it together and a drop over its limit is refused with the reason | gap #27 |
| BRD-02.1 | A lane can be marked as priority queue; the cards of each of its places stand in rank order, unranked ones after them | gap #28 |
| BRD-02.2 | The rank changes by drag and drop, by keyboard and through REST and MCP; a place is ranked anew on every change | gap #28 |
| BRF-01.1 | The columns of a board come from any field of the field catalogue or a tuple of up to three fields; empty values stand in "Ohne Wert"; the definition is versioned and set through UI, REST and MCP | gap #219 |
| BRF-01.2 | DocTypes as the source of a board | gap #224 |
| BRF-02.1 | A drop sets every field of the target column's value(s) in one change and records one event with the values before and after; a field stored in GitLab goes through the outbox | gap #220 |
| BRF-02.2 | A refusal of one field refuses the whole drop; a field that follows from other data cannot be set by a drop | gap #220 |
| BRF-02.3 | In a field with several values a drop from column A to column B replaces A by B and keeps the other values | gap #220 |
| BRF-02.4 | A drop needs the write right, alike on REST and MCP; a drop based on a stale card version is refused | gap #220 |
| BRF-03.1 | A board shows every value or a chosen subset as columns; a card with a value outside the subset stands in a column marked "nicht ausgewählt", never hidden | gap #219 |
| BRF-03.2 | With a subset, dragging sets only the chosen values | gap #220 |
| BRF-04.1 | A new value of a field adds its column without editing the board; a card with several values stands in each of their columns, marked | gap #219 |
| BRF-04.2 | A definition over 100 columns is refused with the reason | gap #219 |
| BRF-05.1 | Rule columns with conditions of the board filter language (values, or ranges of days from today and of numbers) are set through UI, REST and MCP; malformed rules are refused with the reason | gap #221 |
| BRF-05.2 | A card meeting several rule columns stands in the first in board order; cards meeting none stand in the value columns, or in "Sonstige" without axis | gap #221 |
| BRF-05.3 | A drop on a rule column sets its drop values; without any it is refused with "Regelspalte ohne Zielwert" | gap #221 |
| BRF-05.4 | A date rule moves a card when the injected clock passes the threshold, counted in the board's time zone | gap #221 |
| BRF-06.1 | A drop into a workflow state column is a transition request: refused with the reason when no allowed transition leads there, alike on REST and MCP | gap #222 |
| BRF-06.2 | Several transitions to one state are picked by the user; a transition's comment is asked before the move, cancelling leaves the card | gap #222 |
| BRF-06.3 | The server names, per column and lane, whether a drop can set its values and which transitions lead there; the page greys the others | gap #222 |
| BRF-06.4 | Roles, conditions, validators and post-functions of the transition run; every drop that changes the card writes one `moved` entry with board and field values (the trigger `board.card_moved`) | gap #222 |
| BRF-07.1 | Lanes come from one field or a tuple, every value or a chosen subset, set through UI, REST and MCP; a field stands on one axis only | gap #223 |
| BRF-07.2 | A drop into another lane sets the lane values with the same rights, version and WIP checks as columns; a lane outside the subset is no target | gap #223 |
| BRF-07.3 | A lane can be collapsed and opened again, remembered per board in the browser; a collapsed lane shows its card count | gap #223 |
| BRF-07.4 | Merged cells (BRD-01) span lanes from fields; without the lane axis they stay dormant | gap #223 |
| BRD-03.1 | A column can be split into the sub-columns "in Arbeit" and "fertig"; a card moves between them | test |
| BRD-04.1 | The WIP limit stands in the column header; a column over it is marked | test |
| BRD-04.2 | A drop that would pass a column's WIP limit is refused with the reason | gap #783 |
| BRD-04.3 | A dense board as design R1B with a remembered switch between normal and compact cards | test |
| BRD-05.3 | A board per space | test |
| BRD-05.4 | A move into a done column closes the GitLab issue, out of one reopens it; the history keeps the column | test |
