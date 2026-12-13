---
type: Architecture
title: Work items
description: Bundle work-items (issue 21, slice 22) - a team's work items as cards in its space, short info, full page with thread, details, GitLab and files side by side, the remembered detail mode, files of a work item, rights, switches and abuse potential.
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
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| WI-01 | A click on a card shows the short info; "Groß öffnen" the full page | `resources/js/pages/work-items/Index.tsx`, `resources/js/work-items/ShortInfo.tsx` |
| WI-08 | Full page with thread, details, GitLab and files side by side | `/work-items/{item_id}`, `ulb_bundle_work_items::Panel` |
| WI-11 | The person chooses the detail mode (quick view, docked bottom, full page); it is remembered | `resources/js/work-items/detailMode.ts` |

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

# Commands

| Command | Door | Rights |
|---|---|---|
| `work_items.files.index` | `GET /api/work-items/{item_id}/files` | sees the work item (`404`) and its space (`409` without one) |
| `work_items.files.store` | `POST /api/work-items/{item_id}/files` | as above, plus `files.upload` on the team (`403`) before the content is read |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| WI1 | Rights bypass through REST or MCP | Both doors run one command; tests compare status and answer | `attaching_needs_the_upload_right_and_a_visible_work_item` |
| WI2 | Another institute learns that a work item exists | `404` alike for unknown and hidden work items on page, REST and MCP | `the_full_page_shows_thread_details_gitlab_and_files` |
| WI3 | Content probing by members without the right | The right is checked before the content is decoded | `attaching_needs_the_upload_right_and_a_visible_work_item` |
| WI4 | Files of a switched-off bundle leak through work items | `files` off in the space refuses list and attach | `files_switched_off_in_the_space_leave_the_work_item_without_files` |
| WI5 | Mass uploads | The limits of `files` (1 MiB over REST/MCP) and the write limit per account apply | `every_write_command_is_limited_per_account_on_both_doors` |
