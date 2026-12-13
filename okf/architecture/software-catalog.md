---
type: Architecture
title: Bundle software-catalog
description: Backstage-like catalog (#335) - catalog-info.yaml read from GitLab, edits as merge requests, DocType metadata, TechDocs-like docs, dependency graph; slices and planned abuse checks.
tags: [architecture, bundle, catalog, backstage, gitlab, techdocs, doctypes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-11T16:00:00Z }
sources:
  - id: req
    resource: /requirements/software-catalog.md
    title: Requirements CAT-01..05 (owner, 2026-12-11 15:37 UTC)
  - id: descriptor
    resource: https://github.com/backstage/backstage/blob/master/docs/features/software-catalog/descriptor-format.md
    title: Backstage, descriptor format of catalog entities (read 2026-12-11)
  - id: annotations
    resource: https://github.com/backstage/backstage/blob/master/docs/features/software-catalog/well-known-annotations.md
    title: Backstage, well-known annotations (techdocs-ref, orphan, source-location, edit-url)
---

# Scope

Bundle 31 of [bundles](/architecture/bundles.md), requirements CAT-01..05
([req]). Depends only on `gitlab-sync`. Code: crate
`crates/bundles/software-catalog` (format, references, relations, layout,
sanitiser; framework-free) and glue `src/bundles/software_catalog/`
([repository layout](/ops/bundles.md)).

# Decisions

* **[E]** Backstage's descriptor format, unchanged (CAT-02): a file the
  platform writes is read by Backstage and the other way round. Kinds shown:
  Component, API, Resource, System, Domain; other kinds and unknown fields
  are kept on a round trip, never dropped.
* **[V]** Own bundle, not part of `service-catalog` (bundle 17, SVC): that
  one is the service core data set 2.4 and the service engineering process
  and waits for board, approvals and capacity. A core data set entry links a
  catalog System later as an optional integration
  ([bundle dependencies](/architecture/bundle-dependencies.md)).
* **[V]** The repository is the source of truth for its `catalog-info.yaml`.
  The platform reads it from the projects of linked teams (no free URLs) and
  writes only merge requests through the [outbox](/architecture/outbox.md),
  never a default branch, never a merge (CAT-03).
* **[V]** Platform-only metadata (CAT-04: trust class, owning team,
  stakeholders) is a DocType definition file of the bundle with values in
  `jsonb`, in the shape of [DocType engine](/architecture/doctypes.md);
  the engine (bundle 23) loads the same file once it exists. Nothing of it
  goes into the YAML. Trust class: information classes V1..V4 (Q13) unless
  the owner picks another scale (#338).
* **[V]** Documentation (CAT-01) follows the TechDocs convention
  (`backstage.io/techdocs-ref: dir:.`, `mkdocs.yml` nav, Markdown), rendered
  and sanitised in Rust; no MkDocs build in the FROM scratch image.
  Prebuilt sites are linked out (#340).

# Slices

| Issue | Slice | After |
|---|---|---|
| #336 | Format (parse, validate, serialise, references, relations), store, catalog list and entity page, demo set | declare |
| #337 | Read `catalog-info.yaml` from GitLab repositories (poll, blob ids, orphans, duplicates) | #336 |
| #338 | Platform metadata as DocType (trust class, owning team, stakeholders) | #336 |
| #339 | Edit in the UI, merge request with the YAML in the linked repository | #337 |
| #340 | Documentation pages from repositories (TechDocs-like) | #337 |
| #341 | Dependency graph and impact list | #336 |

# Store and doors (#336) [V]

* Table `catalog_entities` (class V2): the complete reference
  `kind:namespace/name` (lower case, unique), the kind, the document as
  `jsonb` (unknown fields kept), the `source` (`demo`; a GitLab project
  and path from #337). `store_source` makes a source's content exactly the
  given entities with one `INSERT ... ON CONFLICT (entity_ref) DO UPDATE
  ... WHERE source = EXCLUDED.source` per entity: a reference another
  source holds is a conflict and stays with the first (Backstage's rule).
* Commands `software_catalog.index` (filters kind, owner, part_of,
  lifecycle, type, q; with the facets) and `software_catalog.show`
  (`/api/catalog/{kind}/{namespace}/{name}`, relations from both ends,
  the canonical YAML); pages `/catalog` and
  `/catalog/{kind}/{namespace}/{name}`. Everyone signed in reads; there is
  no write door until #339.
* The list is computed in memory from all rows (`view::list`): the
  catalog of one department is hundreds of entities, not thousands **[V]**.
* A path value of digits arrives as a number (`rest_input`); names such as
  `2024` are read as text (`names_of_digits_are_found_like_any_other`).
* UI keys from data go through `uiKey` (`resources/js/ui/registry.ts`): a
  reference holds `:` and `/`, which the UI ID rule refuses; the check in
  `resources/js/ui/ui-ids.test.ts` finds template slots of text-like fields
  outside `uiKey`.
* Tailwind reads classes only from `resources/js` and `resources/views`
  (`source(none)` in `resources/css/app.css`): a `"lowercase"` in this
  crate had become a CSS class (`resources/js/build/css-sources.test.ts`).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| C1 | Rights bypass through REST or MCP | Read-only commands, both doors compared; the switch blocks both and the pages | `mcp_answers_like_rest`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| C2 | YAML bombs and huge files fill the memory | Size, node (aliases counted), depth and document limits before and while building the tree | `aliases_count_every_node_they_stand_for`, `every_limit_refuses_with_its_own_error` |
| C3 | Script through YAML text or links | Text is shown as text (React); only absolute `http`/`https` URLs become links, others are listed as text | `only_absolute_web_urls_are_links`, `only_web_links_become_links_and_unknown_fields_are_named` |
| C4 | One repository takes over another's entity | A reference stays with the source that stored it first; a source only changes and removes its own | `a_source_replaces_its_own_entities_and_never_takes_another_ones` |
| C5 | A written file loses or changes data of a hand-written one | Unknown fields kept; canonical writer, round trip over generated files | `generated_files_round_trip_through_write_and_read`, `canonical_order_never_changes_a_value` |
| C6 | Reading arbitrary hosts or repositories (SSRF) | Only projects of linked teams, no URL input | Open, #337 |
| C7 | Merge requests in repositories the user may not manage, or in masses | `software_catalog.manage` on the owning unit on every door, write limit, GitLab review stays the gate | Open, #339 |
| C8 | Script through Markdown docs from repositories | Sanitiser with an allow-list | Open, #340 |
| C9 | Information-class leak: docs or entities of V3 repositories in zone N | Class per entity, graph leaves out what the reader may not see | Open, #338 |
