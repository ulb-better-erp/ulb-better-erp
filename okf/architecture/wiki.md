---
type: Architecture
title: Wiki
description: Bundle wiki (#34, slices #35, #36) - the wiki of a team space stored in the GitLab group wiki of the team, edited in the platform, synced both ways through outbox and pull; pages linked with work items, files one level deep; rights and abuse potential.
tags: [architecture, bundle, wiki, spaces, gitlab]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-12T23:30:00Z }
sources:
  - id: issue-35
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/35
    title: "wiki: Wiki per space stored in GitLab"
  - id: issue-36
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/36
    title: "wiki: Link wiki pages with work items"
  - id: gitlab-group-wikis
    resource: https://docs.gitlab.com/api/group_wikis/
    title: GitLab REST API v4, group wikis (list with content, get, create, edit)
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| CHT-08 | [D] The wiki lives in the team space (follows R1) | slot `wiki`, `/wiki/spaces/{space_id}` |
| GRD-04 | Documentation in the GitLab wiki | `ulb_bundle_wiki` (requests), `src/bundles/wiki/sync.rs` |
| #35 | Pages are edited in the platform; changes made in GitLab appear in the platform | `wiki.store`, `wiki.update`, pull `wiki.pull` / `wiki.sync` |
| CHT-06 | [D] Two-way link between work item and wiki page, files live only in the files store, one level deep (#36) | `src/bundles/wiki/links.rs`, `wiki.links.*`, `wiki.files.store`, `wiki.item_pages` |

# Store [V]

Decided by Claude under the owner's delegation; overridable.

* **The space's wiki is the group wiki of its team's GitLab group**: the
  team unit's link of `gitlab-sync` (`gitlab_group_links`, level `team`)
  names the group. One space per team, one team group per team, so one
  wiki per space. Group wikis need GitLab Premium or Ultimate (GRD-03
  gives Ultimate); further wikis stay in the teams' own projects (CHT-08).
* Without a link the wiki is empty and refuses writes (`422`); the page
  says so. An operator links a team with `gitlab_sync.links.store` or the
  console `gitlab:link <unit> <group id>` (checked against GitLab when it
  is configured, stored unchecked with `--path` before that: an instance
  set up ahead of its GitLab, the browser tests).
* The platform keeps a copy (`wiki_pages`, class V2 like the space's own
  row): slug, title, text, format, `version`, `sync_state` (`pending`,
  `synced`, `failed`). GitLab keeps the history of every page; the page
  links to it. Markdown is shown as text for now.
* `depends_on: gitlab-sync` (no wiki without it). The build order also
  names `files`: a page's attachments (CHT-06, #36) are files of the
  space; `files` and `work-items` are optional integrations.

# Sync [V]

* **Platform -> GitLab** through the outbox: `wiki.store` stores a
  `pending` row and `gitlab.wiki.create`; `wiki.update` needs the
  `version` the editor read (`409` otherwise, so no edit overwrites a newer
  text unseen), raises it and records `gitlab.wiki.update`. Every
  delivery sends the page's text as it is now: an older entry never brings
  back an older text, and GitLab's answer becomes the copy only while the
  version is still the one sent. A create first reads the slug GitLab
  would give the title: the same text is an earlier delivery's page; a
  different text is GitLab's own page and is never overwritten (the page
  shows `failed`). GitLab away, busy or the token refused: retry; any
  other refusal: `failed`. A page GitLab has not created yet cannot be
  changed (`409`); a failed one is created again by its next change.
* **GitLab -> platform** by polling, as for the work items: every minute
  (job `wiki.pull`, per space whose team is linked and whose wiki is on)
  and on `wiki.sync`, the whole group wiki is read
  (`GET /groups/:id/wikis?with_content=1`). A new slug becomes a page, a
  changed title or text replaces the copy (version + 1), a slug gone from
  GitLab removes the copy. A copy with a change of the platform waiting is
  left alone: the outbox sends it and the later write wins, in GitLab. A
  page the platform asked for and GitLab already has is linked by its slug.
* **[U]** GitLab's slug of a title with characters other than spaces may
  differ from the platform's guess (`slug_of`); then a repeated create
  delivery cannot find the page and GitLab refuses the duplicate, so the
  page shows `failed`. Not seen with the recorded answers; check against
  a live GitLab.

# Links and files (#36) [V]

* **Link:** table `wiki_page_links` (page, work item, unique pair; both
  cascade on delete, so a page removed in GitLab takes its links along).
  Only a work item of the space's own team can be linked (`422`
  otherwise): a link shows each side's files on the other, so both sides
  must be seen by the same people. At most 50 work items per page and 50
  pages per work item (`409`), checked in the inserting statement so it
  holds under concurrent links; linking twice changes nothing. The links
  are platform data, not GitLab's: a page waiting for GitLab can be
  linked.
* **Files only in the files store:** a page's file is a row of
  `space_files` in the page's space with origin `wiki` (uploaded through
  `files::upload`, its name and size rules); `wiki_page_files` only says
  which page holds it. Unlinking or removing a page deletes no file.
* **One level deep:** a page lists its own files and the own files of its
  linked work items; a work item lists its own files and the own files of
  its linked pages. The files of another page linked to the same work
  item stay on that page.
* **Switches:** `work-items` off in the space: the page links nothing
  (`409`) and lists no work items. `files` off: no side lists files,
  attaching answers `409`. `wiki` off: the work item's page has no wiki
  panel and `wiki.item_pages` is refused like every command of a
  switched-off bundle.
* The page `/wiki/spaces/{id}` shows beside the open page its work items
  (link, unlink, their files) and its files (attach); the work item's
  page shows a panel "Wikiseiten" with the pages and their files. Demo:
  page "Ablauf Scanauftrag" documents "Viewer für Handschriften" and holds
  "Scanplan.txt".

# Rights [D]

* **See:** whoever sees the space (`spaces::require_visible`), else `404`.
* **Edit and sync now:** the key `wiki.edit` on the space's team (roles),
  else `403`; the role "Leitung" holds it. Linking and unlinking work
  items need it too.
* **Attach a file to a page:** `files.upload` on the space's team, like a
  work item's files; checked before the content is read.
* No person is shown: who changed a page is read in GitLab's history.

# Commands

| Command | REST | What |
|---|---|---|
| `wiki.index` | `GET /api/spaces/{space_id}/wiki` | Where the wiki lives in GitLab, `can_edit`, the pages by title |
| `wiki.show` | `GET /api/spaces/{space_id}/wiki/{page_id}` | One page with text, version and GitLab link |
| `wiki.store` | `POST /api/spaces/{space_id}/wiki` | New page, `201` `pending` |
| `wiki.update` | `PATCH /api/spaces/{space_id}/wiki/{page_id}` | New title or text on a version, `202` `pending` |
| `wiki.sync` | `POST /api/spaces/{space_id}/wiki/sync` | Pull the team's GitLab wiki now |
| `wiki.links.index` | `GET /api/spaces/{space_id}/wiki/{page_id}/links` | The page's work items with their files, the page's files |
| `wiki.links.store` | `POST /api/spaces/{space_id}/wiki/{page_id}/links` | Link a work item of the team, `201` |
| `wiki.links.destroy` | `DELETE /api/spaces/{space_id}/wiki/{page_id}/links/{work_item_id}` | Remove the link |
| `wiki.files.store` | `POST /api/spaces/{space_id}/wiki/{page_id}/files` | Attach a file (base64, 1 MiB), `201` |
| `wiki.item_pages` | `GET /api/work-items/{item_id}/wiki` | The pages of a work item with their files |

Page `GET /wiki/spaces/{space_id}?page=<id>` (Inertia `wiki/Index`): the
pages, one open, its sync state, the forms to write a new page and to
change the open one. Demo set `wiki`: pages in the two demo spaces whose
teams `gitlab-sync`'s demo links.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| W1 | Rights bypass through REST or MCP | One command per action, rights in the shared functions; both doors compared | `only_holders_of_the_key_edit_and_hidden_spaces_stay_hidden`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| W2 | Another institute learns that a space or page exists | Space visibility first, the same `404` on page, REST and MCP; a page is found only through its own space | `only_holders_of_the_key_edit_and_hidden_spaces_stay_hidden`, `a_page_is_reached_only_through_its_own_space` |
| W3 | Overwriting someone's newer text, or a page made in GitLab | `version` on every edit; a create never overwrites a GitLab page of another text; an older delivery sends the newest text | `an_edit_is_sent_to_gitlab_and_an_edit_on_an_older_version_is_refused`, `a_repeated_delivery_finds_its_page_and_a_page_of_gitlab_is_never_overwritten`, `an_older_delivery_sends_the_newest_text_and_never_brings_back_an_older_one` |
| W4 | A title that reaches another GitLab path or query | Titles are names between `/`, slugs are percent-encoded as one path segment | `titles_are_trimmed_names_with_parts`, `slugs_follow_gitlab_and_stay_one_path_segment` |
| W5 | Filling GitLab and the database with pages | 512 KiB per page; one write limit per account on both doors (#237) | `bad_titles_large_texts_and_taken_titles_are_refused`, `every_write_command_is_limited_per_account_on_both_doors` |
| W6 | Confidentiality-class leak: a V3 space's wiki in zone N | Zone N refuses V3 spaces; rows are `Classified` | `zone_n_refuses_v3_and_v4_spaces`, `crates/xtask/src/classes.rs` |
| W7 | Pages of a switched-off wiki still read from GitLab | The pull skips spaces whose wiki is off | `the_scheduled_pull_reads_every_linked_space_whose_wiki_is_on` |
| W8 | Text from GitLab run as script on the platform | Shown as text by React, never as HTML; a Markdown renderer must sanitize | `the_page_shows_the_wiki_with_its_first_page_open` |
| W9 | Files of another team shown through a link | Links only within the space's team; a work item the caller does not see is left out of a page's list | `only_editors_link_and_only_within_the_team_of_the_space` |
| W10 | A page or work item of another space named by id in a link or file command | Every command that names a page reaches it only through its own space; hidden work items are `404` | `every_page_command_refuses_a_page_of_another_space` |
| W11 | Files reached through a chain of links | One level deep: each side lists only the other's own files | `files_of_each_side_show_on_the_other_one_level_deep` |
| W12 | Flooding a page or work item with links or files | 50 links per side in one statement; file size and the write limit per account as for every upload | `a_page_links_at_most_fifty_work_items_and_a_work_item_at_most_fifty_pages`, `attaching_to_a_page_needs_the_upload_right_before_the_content_is_read` |
| W13 | Content of a file probed without the right to attach | Space, page, switch and right before the content is decoded | `attaching_to_a_page_needs_the_upload_right_before_the_content_is_read` |
