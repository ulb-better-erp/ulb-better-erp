---
type: Architecture
title: Board
description: Bundle board (issue 25, slices 26 to 28 and 219) - the Kanban board of a space, columns with sub-columns and WIP limits or from fields, lanes, merged cells and priority queues, moving cards with the GitLab state, rights and abuse potential.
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
  - id: issue-28
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/28
    title: "board: Priority queue lane"
  - id: issue-219
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/219
    title: "board: Columns from any field of a work item"
  - id: flexible
    resource: /requirements/flexible-boards.md
    title: Flexible Kanban boards (BRF-01 to BRF-07), design and slices
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| BRD-01 | Lanes and merged cells in both directions with their own WIP limit (#27) | `ulb_bundle_board::cells`, `board.lanes.update`, `board.cells.update` |
| BRD-02 | A lane as priority queue with ranked cards (#28) | `ulb_bundle_board::queue`, `board.cards.move` with `position` |
| BRF-01, BRF-03, BRF-04 | Columns from fields: field catalogue, axis of 1 to 3 fields, mode all or manual, filter, versioned definition (#219) | `crate::registry::fields`, `ulb_bundle_board::axis`, `board.definition.*` |
| BRD-03 | Sub-columns "in Arbeit" and "fertig" within a column | `ulb_bundle_board::Part`, `Column::split` |
| BRD-04 | WIP limit in the column header; a drop over it is refused | `ulb_bundle_board::{Wip, check_drop}` |
| BRD-04 | Normal and compact cards, the choice remembered in the browser (#284) | `resources/js/board/density.ts`, switch `board.density` |
| BRD-05 | One board per space, in the space's slot "Board" | `/board/spaces/{space_id}`, `board.show` |

Later slices ([flexible]):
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
* **Priority queues (#28):** a lane with `queue` orders the cards of each
  place (field or merged cell, part) by `board_cards.rank`, 1 first;
  unranked cards (from GitLab, or the lane just became a queue) follow,
  newest first. A move into a queue place with `position` (0 first,
  default and past the end: last) ranks the whole place anew 1, 2, 3 ...
  inside the board lock, so ranks never collide; a move out of a queue
  clears the rank. The page ranks by dropping a card on another (it takes
  that place) or, without a mouse, with "einen Platz höher/tiefer" in the
  card's target list.
* **Columns from fields (#219)** [D under the owner's rule of
  2026-12-16: decide on existing decisions, he may revise]: the field
  catalogue is a registry type (`CardField`: key, label, multi, values of
  items, options of a team) that bundles register; work items register
  state, blocked, measure and "Blockiert durch" (several values). A board's
  definition (`boards.definition`, JSON: axis and filter) gets a new
  `definition_version` and a row in `board_definitions` on every change.
  On read the cards pass the filter, the axis derives the columns
  (`ulb_bundle_board::axis::derive`), and each derived column gets a
  `board_columns` row keyed by `value_key` (made with `ON CONFLICT DO
  NOTHING` against a partial unique index), so WIP limits and merged cells
  hold on to it. The hand-made columns, their cards' places and their
  merged cells stay **dormant** while an axis is set and come back without
  it. A read never hides a card, even if the data grew past 100 columns;
  only a new definition is refused over 100. The UI edits one
  axis of up to three fields, the subset of a single field and one filter
  condition; a subset over a tuple and further conditions go through REST
  and MCP and are kept by the form.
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
* **A drop on an axis sets values (#220) [D]:** dropping a card into a
  value column sets every field of the axis whose value differs between
  the column it leaves and the target, in the one transaction of the move.
  Every field is checked for a write first (a field that follows from
  other data, like "Blockiert", has none: `422` before any write); a
  refusal of a field's own rules (a measure with an item of the team
  already) rolls the whole drop back, outbox entries included. A field
  with several values gets the origin column's value replaced by the
  target's (`from_column_id`, else the card's first column); a single
  value is replaced. The state goes to GitLab through the outbox; measure
  and blockers are written on the platform with the checks of their own
  commands. Only selected columns are targets (`409`, also left out of the
  "verschieben" list). The event `moved` carries the values before and
  after per field. Fields register their write as `CardField::write`.
* **Rule columns (#221, BRF-05) [D]:** `definition.rules`, up to 20,
  each with a name (unique, not "Sonstige"), 1 to 10 conditions and an
  optional drop action `set`. A condition is the filter language: values of
  a field, or a `range` (inclusive, one end open) over a date field in days
  from today or over a number field; the board filter takes ranges too.
  Catalogue fields have a kind (choice, date, number); dates and numbers
  are refused on a column axis. Rule columns stand before the value
  columns; a card meeting several stands in the first, the others in the
  value columns, or in "Sonstige" without axis. Rule columns are
  board_columns rows whose `value_key` is `["\u001frule", name]`
  ("Sonstige": `["\u001frule", null]`); value keys never start with that
  control character. Today counts in Europe/Berlin (the library's time
  zone) from the framework clock, so tests travel in time. A drop on a rule
  column sets its `set` values (out of a rule column the old values count
  as none); without `set`, and on "Sonstige", it is refused with 409.
  Fields for ranges: `work_items.forecast` (the measure part's forecast
  day) and `work_items.blocker_count`. The form edits one condition and one
  drop value per rule and keeps the rest.
* **Lanes from fields (#223, BRF-07) [D]:** `definition.lanes` is an
  axis like the column axis (one to three choice fields, mode all or
  manual, at most 100 lanes); lane rows keep `value_key` like derived
  columns, lanes set up by hand stay dormant meanwhile (and
  `board.lanes.update` answers 422). A card stands in ONE lane, the first
  of its keys in lane order (copies only across columns). A drop into
  another lane sets the lane fields' values the same way as columns, in
  the same transaction and after the same checks; a lane outside the subset
  is no target (409). A field may stand on one axis only (422), so a drop
  never sets it twice. Rule lanes are not built: BRF-07 asks for fields and
  combinations. Collapsing is per browser (localStorage
  `ulb.board.collapsed`, per space), like the card density; a lane that a
  merged cell spans together with another lane does not collapse, so the
  table keeps its shape.
* **Drop runs the workflow (#222, BRF-06) [D]:** the workflows bundle
  registers the field `workflows.state` (the state of work item `WI-n`'s
  workflow document, or the bound workflow's initial state). Its write is
  a transition request through `workflows::transition`, so roles,
  conditions, validators and post-functions run as on the document page,
  inside the move's transaction. `CardField::choices` names the
  transitions a user may run now by target state; `board.cards.targets`
  answers per column and lane whether a drop can set its values and which
  transitions lead there, and the page greys the rest while a card is
  dragged or its "verschieben" list is open. Several transitions, or one
  with a comment validator, open a transition screen first; cancelling
  sends nothing. Without a picked transition the server refuses several
  (409) and none (409 with the state); a picked key that does not lead
  there is 422. The `moved` entry carries `board` and `fields`: it is the
  trigger `board.card_moved` (no second event). An approved flow as a
  post-function (AUT-05) needs the automation bundle (#81), so AUT-05
  moved to that gap. No end-to-end test binds work items to a workflow:
  a binding is instance-wide and would change the work items of every
  other spec running at the same time; the page logic is unit-tested
  (`moves.test.ts`, `transition.test.tsx`).
* **Card versions (#220) [D]:** `board_cards.version` starts at 1 with a
  card's first move and rises with each; a card never moved is version 0.
  A move may send the version the page shows; a different stored version
  is refused (`409`) and the page reloads the board, so of two users
  dropping one card the second, stale drop is refused.
* **Columns** are set up by `spaces.manage`: the whole list at once; a
  column given with its `id` keeps its cards, one left out is removed and
  its cards stand where their state puts them. 1 to 100 columns, unique
  names, at least one open and one done column. On an axis board the
  columns come from the definition; `board.columns.limit` sets the WIP
  limit of any one column, also of a value column.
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
| `board.definition.show` | `GET /api/board/spaces/{space_id}/definition` | sees the space (`404`) |
| `board.definition.update` | `PUT /api/board/spaces/{space_id}/definition` | `spaces.manage` on the team (`403`); `422` with the reason |
| `board.columns.limit` | `PUT /api/board/spaces/{space_id}/columns/{column_id}/limit` | `spaces.manage` on the team (`403`); `404` for a column of another board |
| `board.cards.targets` | `GET /api/board/cards/{item_id}/targets` | sees the work item (`404`) |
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
| BD7 | Lanes or columns of another board named in a merged cell or a move | Only lanes and columns of this board count (`422`) | Open, #27 |
| BD9 | Ranks forged to push a card ahead in another team's queue | Ranks are written only by `board.cards.move` with the write right on the card's team, for the place of the card's own board | Open, #28 |
| BD10 | A field used to read values of another team's cards | Field reads get only the ids of the board's own cards (its space's team, after the read check) | Open, #219 |
| BD11 | A huge definition slowing every read | At most 3 fields, 100 columns, 10 filter conditions; refused with the reason | Open, #219 |
| BD12 | A drop used to set a field the user may not change, or a value of another team | Each field's write checks its own right and rules as its own command does (measure: one item per team; blockers: only visible items) | Open, #220 |
| BD13 | A stale drop overwriting another user's move | A drop sends the card version; a different stored one is refused inside the board lock | Open, #220 |
| BD14 | A rule set up to slow every read (many rules, wide ranges) | At most 20 rules of 10 conditions, bounds within 100000; conditions are evaluated in memory over the board's 500 cards | Open, #221 |
| BD15 | A drop used to skip a workflow's checks | The drop calls the one transition path of the workflows bundle; roles, conditions and validators are checked there, alike for REST and MCP | Open, #222 |
| BD8 | A merged cell's WIP limit passed by dropping on a field other than its first | Every field of a cell takes the card to the cell's first field; the limit is checked inside the board lock | Open, #27 |
