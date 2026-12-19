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
| BRD-01.1 | A board has lanes (swimlanes) set up by its managers; fields merge into cells horizontally (one lane over several columns) and vertically (one column over several lanes), not over open and done columns together | test |
| BRD-01.2 | A merged cell has its own WIP limit; its cards stand in it together and a drop over its limit is refused with the reason | test |
| BRD-02 | Prioritäten-Queue als Lane | gap #28 |
| BRD-03.1 | A column can be split into the sub-columns "in Arbeit" and "fertig"; a card moves between them | test |
| BRD-04.1 | The WIP limit stands in the column header; a column over it is marked | test |
| BRD-04.2 | A drop that would pass a column's WIP limit is refused with the reason | gap #783 |
| BRD-04.3 | A dense board as design R1B with a remembered switch between normal and compact cards | test |
| BRD-05.3 | A board per space | test |
| BRD-05.4 | A move into a done column closes the GitLab issue, out of one reopens it; the history keeps the column | test |
| BRF-01 | Flexible boards | gap #224 |
| BRF-02 | Flexible boards | gap #220 |
| BRF-03 | Flexible boards | gap #220 |
| BRF-04 | Flexible boards | gap #219 |
| BRF-05 | Flexible boards | gap #221 |
| BRF-06 | Flexible boards | gap #222 |
| BRF-07 | Flexible boards | gap #223 |
