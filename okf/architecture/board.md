---
type: Architecture
title: Board
description: Bundle board (issue 25, slices 26 and 27) - the Kanban board of a space, columns with sub-columns and WIP limits, lanes and merged cells, moving cards with the GitLab state, rights and abuse potential.
tags: [architecture, bundle, board, kanban, work-items, gitlab]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T17:00:00Z }
sources:
  - id: issue-25
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/25
    title: "Bundle board"
  - id: issue-26
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/26
    title: "board: Kanban board with swimlanes and WIP limits"
  - id: issue-27
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/27
    title: "board: merged cells"
  - id: flexible
    resource: /requirements/flexible-boards.md
    title: Flexible Kanban boards (BRF-01 to BRF-07), design and slices
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| BRD-01 | Lanes and merged cells in both directions with their own WIP limit (#27) | `ulb_bundle_board::cells`, `board.lanes.update`, `board.cells.update` |
| BRD-03 | Sub-columns "in Arbeit" and "fertig" within a column | `ulb_bundle_board::Part`, `Column::split` |
| BRD-04 | WIP limit in the column header; a drop over it is refused | `ulb_bundle_board::{Wip, check_drop}` |
| BRD-04 | Normal and compact cards, the choice remembered in the browser (#284) | `resources/js/board/density.ts`, switch `board.density` |
| BRD-05 | One board per space, in the space's slot "Board" | `/board/spaces/{space_id}`, `board.show` |

Later slices ([flexible]): priority queue lane (#28),
columns and lanes from any field (#219 to #224).

# Layout [V]

* Crate `ulb-bundle-board` (rules, no web framework), glue
  `app::bundles::board` (models, migration `create_board_tables`, commands,
  page, demo set). Depends on `work-items` (and through it on
  `gitlab-sync`): the cards are the work items of the space's team, read
  through their public API.
* **Tables:** `boards` (one per space, made on first read with the default
  columns "Bereit", "In Arbeit" (split, WIP 3), "Erledigt" (done); a single
  `INSERT ... ON CONFLICT` claims it), `board_columns` (position, name, WIP
  limit, split, done), `board_cards` (where a work item stands: column,
  part, and the GitLab state the move asked for).
* **Lanes and merged cells (#27):** `board_lanes` (position,
  name; a new board has the one lane "Alle Karten"), `board_cells` (name,
  WIP limit, first and last lane and column by id, corners in any order),
  `board_cards.lane_id` (`NULL` or a removed lane: the first lane). A
  merged cell is a rectangle of the grid lanes x columns: at least two
  fields, no overlap, never over open and done columns together (a card in
  it would have no GitLab state). A card dropped on any field of a cell
  stands at its first lane and column, so the cell's cards stand together
  and count toward its own WIP limit as well as the column's. Lane and
  column changes remove the cells that no longer fit (`prune_cells`); a
  read skips them meanwhile.
* **Where a card stands:** at its stored place while that agrees with its
  GitLab state; else in the first column that does (closed: first done
  column, open: first open column). So a change in GitLab moves the card
  and no card is ever hidden. While GitLab has not taken a move yet
  (`pending`), the state the move asked for counts, so the card does not
  jump back.
* **A move** locks the board row (`UPDATE boards SET version = version + 1`)
  so two drops into one column cannot both pass the WIP limit, checks the
  part and the limit (the dropped card is not counted twice), writes the
  place with `INSERT ... ON CONFLICT (work_item_id)`, sends a state change
  to GitLab through the outbox when the target's done flag differs from
  the state (`gitlab_sync::items::queue_change`), and appends the event
  `moved` with the column to the work item's history, so the flow counts
  the time per column (WI-07).
* **Columns** are set up by `spaces.manage`: the whole list at once; a
  column given with its `id` keeps its cards, one left out is removed and
  its cards stand where their state puts them. 1 to 100 columns, unique
  names, at least one open and one done column.
* **WIP counts** the cards of the shown board (newest 500 work items of the
  team), both parts of a split column; a column over its limit (through
  GitLab or a lowered limit) is marked in the header.
* **Page:** a table of lanes (rows) and columns, a merged cell as one
  table cell spanning its rows and columns with its own header; columns side by side, the limit as "n von m Karten" in the
  header, red border when over it. Cards move by drag and drop or, without
  a mouse, with the card's "verschieben" button and a list of targets.

# Commands

| Command | Route | Right |
|---|---|---|
| `board.show` | `GET /api/board/spaces/{space_id}` | sees the space (`404`) |
| `board.columns.update` | `PUT /api/board/spaces/{space_id}/columns` | `spaces.manage` on the team (`403`) |
| `board.lanes.update` | `PUT /api/board/spaces/{space_id}/lanes` | `spaces.manage` on the team (`403`) |
| `board.cells.update` | `PUT /api/board/spaces/{space_id}/cells` | `spaces.manage` on the team (`403`) |
| `board.cards.move` | `POST /api/board/cards/{item_id}/move` | `gitlab_sync.items.write` on the team (`403`); `409` full column or cell, or not in GitLab yet |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| BD1 | Rights bypass through REST or MCP | Both doors run one command; tests compare status and answer | `moving_needs_the_write_right_a_known_column_and_gitlab_for_a_state_change` |
| BD2 | Another institute learns that a board or work item exists | `404` alike for an unknown and a hidden space or work item | `each_space_has_one_board_with_ready_in_progress_and_done` |
| BD3 | A card moved into a column of another space's board | Only a column of the work item's own board is a target (`422`) | `moving_needs_the_write_right_a_known_column_and_gitlab_for_a_state_change` |
| BD4 | A WIP limit passed by parallel drops | The board row is locked for every write; the limit is checked inside the lock | `the_wip_limit_stands_in_the_header_and_refuses_a_drop_over_it` |
| BD5 | Columns of another board kept by id | An id must name a column of this board, once (`422`) | `managers_set_up_columns_and_cards_of_kept_columns_stay` |
| BD6 | Mass moves or definitions | At most 100 columns, 100 lanes, 100 merged cells; the write limit per account applies | `every_write_command_is_limited_per_account_on_both_doors` |
| BD7 | Lanes or columns of another board named in a merged cell or a move | Only lanes and columns of this board count (`422`) | `managers_add_lanes_and_merge_cells_in_both_directions` |
| BD8 | A merged cell's WIP limit passed by dropping on a field other than its first | Every field of a cell takes the card to the cell's first field; the limit is checked inside the board lock | `cards_in_a_merged_cell_stand_together_under_its_own_limit` |
