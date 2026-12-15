---
type: Architecture
title: Work items
description: Bundle work-items (issue 21, slices 22 and 23) - cards, short info, full page, detail mode, files, links (blocks, relates), checklists of artifacts, flow figures and timeline, rights, switches and abuse potential.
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
| WI5 | Mass uploads | The limits of `files` (1 MiB over REST/MCP) and the write limit per account apply | `every_write_command_is_limited_per_account_on_both_doors` |
