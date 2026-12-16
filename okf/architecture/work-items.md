---
type: Architecture
title: Work items
description: Bundle work-items (issue 21, slices 22 to 24) - cards, short info, full page, detail mode, files, links, checklists, flow and timeline, measures across teams, work items from tickets, rights, switches and abuse potential.
tags: [architecture, bundle, work-items, gitlab, spaces]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-12T23:30:00Z }
sources:
  - id: issue-21
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/21
    title: "Bundle work-items"
  - id: issue-22
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/22
    title: "work-items: Work item short info and full page"
  - id: issue-23
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/23
    title: "work-items: Links, checklists and history"
  - id: issue-24
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/24
    title: "work-items: Ownership by team and cross-team measures"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| WI-01 | A click on a card shows the short info; "Groß öffnen" the full page | `resources/js/pages/work-items/Index.tsx`, `resources/js/work-items/ShortInfo.tsx` |
| WI-08 | Full page with thread, details, GitLab and files side by side | `/work-items/{item_id}`, `ulb_bundle_work_items::Panel` |
| WI-11 | The person chooses the detail mode (quick view, docked bottom, full page); it is remembered | `resources/js/work-items/detailMode.ts` |
| WI-05 | Links blocks, is blocked by, relates to; a blocked card shows a hint | `ulb_bundle_work_items::links`, `work_items.links.*` |
| WI-04 | Checklists on work items and other artifacts that register them | `ulb_bundle_work_items::checklists`, `ChecklistHost`, `work_items.checklists.*` |
| WI-07 | History: time per column, flow time, waiting time, flow efficiency, timeline of events | `ulb_bundle_work_items::flow`, `work_items.flow`, `events.history` |
| WI-09 | Each work item has one team; work across teams is a measure with one work item per team, its forecast follows the slowest part | `work_items.org_unit_id NOT NULL`, `ulb_bundle_work_items::measures`, `work_items.measure.*` |
| WI-06 | A work item made from a ticket links to the ticket and back | `gitlab_sync.items.store` with `from`, `references::link_derived`, `Linked` on both pages |

# Layout [D]

Decided by Claude under the owner's delegation; overridable.

* The work items are the read model of `gitlab-sync` (`WorkItem`, its
  public `items::visible_item`, `delivery::delivery_of`); the bundle
  declares `depends_on: gitlab-sync` ([bundle dependencies](/architecture/bundle-dependencies.md)).
  Pure rules in `crates/bundles/work-items`, glue in `src/bundles/work_items/`.
* **Space of a work item [V]:** the space of its team (one space per
  team). Its thread (chat, CHT-04) and its files lie there; the bundle's
  switch for that space decides for its pages and commands. A team
  without a space has a work item without thread and files; the page
  says why.
* **Cards [V]:** `/work-items/spaces/{space_id}` shows the team's work
  items newest first (100). The board (#26) takes the cards over with
  columns; until then this list is where a card is clicked.
* **Detail mode [V]:** quick view (the short info in a `<dialog>`),
  docked bottom (the short info in a region below the cards, the list
  stays usable) or full page. Remembered in the browser
  (`ulb.workItems.detailMode`), like the theme and the chat column; an
  unknown value falls back to the quick view.
* **Full page [V]:** four panels in reading order thread, details,
  GitLab, files; two columns on a wide screen, one below the other on a
  narrow one. The thread panel is the chat of the team's space opened on
  the work item's thread; the chat column shows the space chat.
* **Files [V]:** a file of a work item is a file of the team's space with
  origin `work-item` plus a row `work_item_files` (one work item per
  file). Attaching needs `files.upload` on the team; listing needs the
  space. `files` is an optional integration: off in the space, the work
  item has no files (`409`, the page says so). The views name no
  uploader (who uploaded is on the space's file list under RCH-02).

# Links, checklists, history (#23) [V]

* **Links [D]** (slice decision): the kinds of GitLab, blocks, is blocked
  by, relates to. Stored once per pair and kind (`work_item_links`:
  `blocks` from blocker to blocked, `relates` from the smaller number),
  so both sides read the same link their way. No self link, no block
  both ways, at most 50 links per work item. A link to a work item the
  reader cannot see is left out; the target of a new link must be
  visible (`422` alike for unknown and hidden). Changing links needs
  `gitlab_sync.items.write` on the work item's unit. Links stay on the
  platform for now; writing them to GitLab's issue links is a follow-up.
* **Blocked hint:** a card shows "Blockiert" while a work item that is
  not closed blocks it, visible or not (it tells only that it waits).
  The board (#26) shows the same flag on its cards.
* **Checklists:** `checklist_entries` per artifact ID; an artifact type
  joins with `inventory::submit! { ChecklistHost { prefix, access } }`
  (`404` unless the caller sees the artifact, its space for the switch,
  whether the caller may write). Work items: read who sees them, write
  with `gitlab_sync.items.write`. Tickets (#391): read and write for the
  service team (who sees the ticket's space), `404` for the requester as
  for an unknown ticket; the ticket page shows it to the team only, and
  not while `work-items` is off in the space. One line, at most 500
  characters, at most 100 entries.
* **Flow:** from the event log of the work item. A step is where an
  event left it: the board's `column` once recorded, else its GitLab
  state; a change that keeps the column is no step. Flow time runs from
  the first step to the last done column (closed, done, erledigt) or to
  now; waiting time is time in waiting columns (waiting, blocked, wartet,
  blockiert, until the board marks its own); efficiency = (flow − waiting)
  / flow. The timeline is `events.history` with its person rules.

# Measures and tickets (#24) [V]

* **One team [D]:** a work item belongs to exactly one team, its unit
  (`work_items.org_unit_id`, not null). Moving it to another team is a
  GitLab move and not part of this slice.
* **Measure [D]** (slice decision WI-09): work across teams becomes one
  measure with one work item per team (`measures`, `measure_parts`; the
  database keeps one part per team and one measure per work item, so two
  requests at once cannot both pass). At most 20 teams.
* **Forecast [V]:** each team keeps a day for its part (`forecast_on`,
  YYYY-MM-DD) until the capacity bundle forecasts it (KAP-04). The
  measure's forecast is the latest day of its open parts and names that
  part; it is unknown while an open part has no day; done when every
  part is closed.
* **Visibility [V]:** a measure is reached through one of its work items:
  who sees that work item sees the measure with the parts they see; the
  others are only counted, and the slowest part is named only if seen.
  Starting, joining, a forecast and leaving need `gitlab_sync.items.write`
  on the work item's unit; joining needs it on both work items' units, so
  no team pulls another team's work in. A measure without parts is
  removed.
* **From a ticket (WI-06) [V]:** `gitlab_sync.items.store` takes `from`,
  an artifact ID the caller sees (else `422`, alike for unknown, hidden
  and malformed); the new work item and the artifact get a references
  link in the same transaction. The work item's links panel and the
  ticket (for its team) list the linked entries and lead to the
  references page to edit them. The ticket flow that creates one work
  item per team (#51) uses this.

# Commands

| Command | Door | Rights |
|---|---|---|
| `work_items.files.index` | `GET /api/work-items/{item_id}/files` | sees the work item (`404`) and its space (`409` without one) |
| `work_items.files.store` | `POST /api/work-items/{item_id}/files` | as above, plus `files.upload` on the team (`403`) before the content is read |
| `work_items.links.index` | `GET /api/work-items/{item_id}/links` | sees the work item; links to hidden items left out |
| `work_items.links.store` / `.destroy` | `POST /api/work-items/{item_id}/links`, `DELETE …/links/{link_id}` | `gitlab_sync.items.write` on the unit (`403`) |
| `work_items.checklists.show` | `GET /api/checklists/{artifact}` | the host's read rule (`404`) |
| `work_items.checklists.store` / `.update` / `.destroy` | `POST /api/checklists/{artifact}`, `PATCH`/`DELETE …/{entry_id}` | the host's write rule (`403`) |
| `work_items.flow` | `GET /api/work-items/{item_id}/flow` | sees the work item |
| `work_items.measure.show` | `GET /api/work-items/{item_id}/measure` | sees the work item; parts of hidden items only counted |
| `work_items.measure.store` / `.update` / `.destroy` | `POST`/`PATCH`/`DELETE /api/work-items/{item_id}/measure` | `gitlab_sync.items.write` on the unit (`403`) |
| `work_items.measure.parts.store` | `POST /api/work-items/{item_id}/measure/parts` | `gitlab_sync.items.write` on both units; the joining item must be visible (`422`) |

# Closing package (#21)

How the bundle meets the acceptance criteria every bundle shares
([bundles](/architecture/bundles.md)):

| Criterion | Where it holds |
|---|---|
| All slices closed | #22, #23 and #24 (PR 362) merged |
| The switch blocks an action and a view | Generic over every bundle: `every_switch_blocks_every_command_and_view_of_its_bundle` |
| Every command on REST and MCP | Generic: `every_get_command_answers_alike_on_both_doors`, `every_write_command_refuses_alike_on_both_doors`; the bundle's own tests compare both doors per command (`tests/work_item_links.rs`, `tests/work_item_measures.rs`, `tests/work_item_page.rs`) |
| Abuse potential completed | The section below, WI1 to WI13; `cargo xtask abuse-tests` checks that every named test exists and, since #21, that no row ID is used twice on a page (WI9 was) |
| Playwright | `e2e/tests/work-items.spec.ts`: short info, full page, detail mode, links, checklist and history, measures |
| Requirement criteria | WI-09.1 flipped to `test`; WI-06.1 stays a gap of #51 (work items from a ticket for several teams, bundle tickets) |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| WI1 | Rights bypass through REST or MCP | Both doors run one command; tests compare status and answer | `attaching_needs_the_upload_right_and_a_visible_work_item` |
| WI2 | Another institute learns that a work item exists | `404` alike for unknown and hidden work items on page, REST and MCP | `the_full_page_shows_thread_details_gitlab_and_files` |
| WI3 | Content probing by members without the right | The right is checked before the content is decoded | `attaching_needs_the_upload_right_and_a_visible_work_item` |
| WI4 | Files of a switched-off bundle leak through work items | `files` off in the space refuses list and attach | `files_switched_off_in_the_space_leave_the_work_item_without_files` |
| WI6 | Links reveal hidden work items | Hidden targets are refused like unknown ones and left out of lists; the hint names no item | `changing_links_needs_the_write_key_and_hides_hidden_items`, `bad_links_are_refused_alike_on_both_doors` |
| WI7 | A checklist entry of another artifact changed through a visible one | An entry is found only through its own artifact | `checklists_refuse_bad_texts_strangers_and_foreign_entries` |
| WI9 | The requester of a ticket reads the team's working steps | A ticket's checklist answers the requester `404` on both doors, the page leaves it out | `the_requester_never_sees_the_checklist_of_their_ticket` |
| WI8 | Mass links or entries | At most 50 links and 100 entries; the write limit per account applies | `duplicates_cycles_and_too_many_links_are_refused`, `a_checklist_holds_at_most_a_hundred_entries` |
| WI13 | One team pulls another team's work into its measure | Joining needs the write key on both units; both doors refuse alike | `changing_a_measure_needs_the_write_key_on_every_team_it_touches` |
| WI10 | A measure reveals other institutes' work | Hidden parts are only counted; the slowest part is named only if seen; hidden and unknown items refused alike | `changing_a_measure_needs_the_write_key_on_every_team_it_touches` |
| WI11 | A work item linked to a ticket the creator cannot see | `from` must be visible to the caller; unknown, hidden and malformed IDs refused alike, nothing stored | `a_work_item_made_from_an_artifact_links_to_it_both_ways` |
| WI12 | Mass parts or measures | At most 20 teams per measure, one measure per work item; the write limit per account applies | `one_work_item_per_team_and_at_most_twenty_teams`, `every_write_command_is_limited_per_account_on_both_doors` |
| WI5 | Mass uploads | The limits of `files` (1 MiB over REST/MCP) and the write limit per account apply | `every_write_command_is_limited_per_account_on_both_doors` |
