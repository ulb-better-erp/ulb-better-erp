---
type: Architecture
title: Files
description: Bundle files (#32, first slice #33) - the files of a space as a sorted list with origin badge, upload and download through page, REST and MCP, the file store behind a port, rights and abuse potential.
tags: [architecture, bundle, files, spaces, storage]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T07:00:00Z }
sources:
  - id: issue-33
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/33
    title: "files: File list with origin badge"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| CHT-07, GRD-04 | Files per space in the platform's file store (Nextcloud port behind an interface) | `src/bundles/files/store.rs` |
| CHT-07 | Sorted list, origin badge (work item, wiki, chat, ticket), details on hover | `ulb_bundle_files::order`, `Origin`; `resources/js/pages/files/Index.tsx` |
| CHT-07 | Upload and download through UI, REST and MCP with rights checks | `files.index`, `files.store`, `files.show`; `/files/spaces/{space_id}` |

# Layout [D]

Decided by Claude under the owner's delegation; overridable.

* Framework-free rules in `crates/bundles/files` (`ulb-bundle-files`):
  names, size limit, origin, order, base64, storage path, content type,
  `Content-Disposition`. The glue in `src/bundles/files/` stores the rows
  (`space_files`), checks rights and talks to the store
  ([bundles](/ops/bundles.md), "First bundle").
* **File store behind a port [V]:** the bundle reads and writes bytes only
  through `store::put` and `store::get`. The adapter today is Laravel's
  default disk (`FILESYSTEM_DISK`, the private `local` disk unless set);
  a Nextcloud adapter (WebDAV) is a follow-up behind the same two
  functions. The store path is `files/spaces/<space>/<file>`, built from
  numbers only: a file name never reaches a path.
* **Origin:** `upload`, `work-item`, `wiki`, `chat`, `ticket`, stored per
  row (database check). Other bundles call `files::upload` with their
  origin; until they exist, every file is `upload`.
* **Order:** by name ignoring case (default), newest first or largest
  first; ties by id. An unknown sort key falls back to name.
* **Size [V]:** at most 10 MiB per file through the page (multipart,
  Laravel's 16 MB form limit). REST and MCP carry the bytes as base64 in
  JSON, which Laravel reads up to 2 MB, so an upload there has at most
  1 MiB (`413` above, checked before decoding); a download has no such
  limit. A streaming upload (or the Nextcloud adapter's own) can lift it.
* **Names:** trimmed, 1 to 255 bytes, one path segment (no `/`, `\`,
  control characters, `.` or `..`), else `422`.
* **Type:** read from the first bytes (`infer`), never from the name;
  `application/octet-stream` when unknown.
* **Rows are V2** like the space's own row; a V3 space's files exist only
  in zone V3, because zone N refuses V3 spaces
  ([spaces](/architecture/spaces.md)).

# Rights [D]

* **See, list, download:** whoever sees the space
  (`spaces::require_visible`), else `404`.
* **Upload:** the key `files.upload` on the space's team (roles, #9), else
  `403`; the role "Leitung" holds it. A hidden space answers `404` before
  the content is read.
* **Persons (RCH-02):** the uploader is named only to who sees them as a
  person (`org::persons_seen_by`); the level above sees the files, with
  `uploaded_by: null`.
* No delete and no rename in this slice.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| F1 | Rights bypass through REST or MCP | One command per action, rights in `run`; both doors compared | `mcp_answers_like_rest`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| F2 | Another institute learns that a file exists | Space visibility first, same `404` on page, REST and MCP; a file is found only through its own space | `only_holders_of_the_key_upload_and_hidden_spaces_stay_hidden`, `a_file_is_reached_only_through_its_own_space` |
| F3 | Path traversal through the file name | The store path holds only the space and file ids; names are one segment | `storage_paths_hold_numbers_only`, `bad_names_large_files_and_bad_content_are_refused` |
| F4 | Stored XSS: an uploaded HTML file opened on the platform's origin | Download always `attachment`, `X-Content-Type-Options: nosniff`, type never from the name | `downloads_are_attachments_that_browsers_do_not_sniff` |
| F5 | Disk filling and mass uploads | 10 MiB per file (1 MiB over REST and MCP), checked before decoding; one write limit per account on both doors (#237) | `oversized_base64_is_refused_before_decoding`, `rest_carries_up_to_one_mebibyte_and_the_page_up_to_ten`, `every_write_command_is_limited_per_account_on_both_doors` |
| F6 | Persons of a team shown to the level above | Uploader named only to who sees the person | `uploaders_are_named_only_to_who_sees_them` |
| F7 | Confidentiality-class leak: a V3 space's files in zone N | Zone N refuses V3 spaces; rows are `Classified` | `zone_n_refuses_v3_and_v4_spaces`, `crates/xtask/src/classes.rs` |
| F8 | No quota per space or team | Not yet: the write limit caps the rate, not the total | Open, #32 |
| F9 | A file attached to a hidden artifact (a work item flagged as possibly V4, an artifact classed above the reader) stays listed and downloadable in the space's files (#995) | A bundle that attaches files declares `files::FileHolder` next to its code (work items, wiki); list, command and page leave out a file whose holder is hidden, and answer like a missing file. Open: files a requirement or a linked design only references by id (#1104) | `tests/wiki_links.rs`, `a_file_is_hidden_in_the_spaces_files_with_the_artifact_that_holds_it`, `every_origin_a_bundle_uploads_with_declares_its_holder` |
