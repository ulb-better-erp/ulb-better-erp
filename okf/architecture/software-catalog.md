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
* **[V]** Platform-only metadata (CAT-04: confidentiality classes, owning team,
  stakeholders) is a DocType definition file of the bundle with values in
  `jsonb`, in the shape of [DocType engine](/architecture/doctypes.md);
  the engine (bundle 23) loads the same file once it exists. Nothing of it
  goes into the YAML. **[E]** Peter 2026-12-13: the class is called
  Vertraulichkeitsklasse (confidentiality class) and is given separately
  for a service's data, software code and documentation, each on the
  scale V1..V4 (Q13).
* **[V]** Documentation (CAT-01) follows the TechDocs convention
  (`backstage.io/techdocs-ref: dir:.`, `mkdocs.yml` nav, Markdown), rendered
  and sanitised in Rust; no MkDocs build in the FROM scratch image.
  Prebuilt sites are linked out (#340).

# Slices

| Issue | Slice | After |
|---|---|---|
| #336 | Format (parse, validate, serialise, references, relations), store, catalog list and entity page, demo set | declare |
| #337 | Read `catalog-info.yaml` from GitLab repositories (poll, blob ids, orphans, duplicates) | #336 |
| #338 | Platform metadata as DocType (confidentiality classes, owning team, stakeholders) | #336 |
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

# Reading from GitLab (#337) [V]

* Every 15 minutes (job `software_catalog.sync`, `without_overlapping`) and
  on the command `software_catalog.sync` (`POST /api/catalog/sync`,
  `gitlab_sync.manage` at the root, like the work item pull), every project
  of a team linked to GitLab is read. Projects directly in the department
  and of unlinked teams are not read.
* One request per project: the top of the default branch's tree
  (`GET /projects/:id/repository/tree`) names the blob id of
  `catalog-info.yaml`. Only an id not read before costs the blob
  (`GET /projects/:id/repository/blobs/:sha`); only a Git object id (hex,
  40 or 64) goes into that path. The size is checked before decoding and
  after. A 404 tree is an empty repository: no file.
* Table `catalog_sources` (one row per source, `gitlab:<project id>` or the
  demo set): the team's organisation unit, the project's path and URL, the
  state `read`, `missing`, `broken` or `gone`, the blob read last, the
  refused documents and the conflicts. A project without a file gets a row
  only once it had one.
* A new blob replaces the project's entities (`store_source`); a file with
  no accepted document is `broken`. A file that is gone, broken, or whose
  project left the linked teams leaves its entities as orphans (Backstage's
  rule): they stay and the page says why; the file back clears it. A
  failure of GitLab (no answer, refused) changes nothing and is reported.
* A reference two files declare stays with the first. The second file's
  source lists it as a conflict and is read again each run (so it takes the
  reference once the first lets go); the entity page names the other file.
  An orphan keeps its reference.
* Backstage's location annotations are set from the project's URL
  (`managed-by-location`, `managed-by-origin-location` always; `view-url`,
  `edit-url`, `source-location` unless the file names its own); the page
  links the file and its editor when they are web URLs.
* The crate depends on `ulb-bundle-gitlab-sync` for the requests and the
  transport (`api`), as `BundleEntry::depends_on` declares; the glue uses
  gitlab-sync's `commands` (structure, links, the operator check).

# Extra information (#338) [V]

* What the department records beside the file (CAT-04) is data: the
  definition `catalog-entity-meta` (crate `fixtures/catalog-entity-meta.json`)
  lists the fields with key, label and type (`text`, `select`, `org_unit`,
  `stakeholders`). A new field there appears in the form, REST and MCP
  without code. Confidentiality classes (Vertraulichkeitsklassen) are a
  field type of their own, `confidentiality`: options are classes V1 to
  V3, the field is required, V4 is refused (it never enters this
  platform). Which classes an entity has is data too ([E] Peter
  2026-12-13: configurable and extensible via the doctype); bundled are
  `confidentiality_data`, `confidentiality_code` and `confidentiality_docs`
  (data, software code, documentation). A class field may say what it
  `governs`: exactly one governs the catalog `entry`, at most one the
  `docs` (without one the docs follow the entry's class), at most one the
  `data` (#368; without one every service counts as V2); other classes
  are recorded and shown. Values stored with the earlier single
  `information_class` were copied to the three bundled classes by a
  migration.
* Table `catalog_entity_meta` (one row per lowercase entity reference,
  values as JSON). Values are checked against the definition: unknown
  fields refused, empty ones dropped, defaults filled; a stakeholder is a
  person or a unit with a role, at most 50, no pair twice.
* [V] What the bundled classes decide: the catalog entry is read from the
  code repository, so the code class governs it: an entity whose code
  class the zone does not admit (`ZONE.admits`, so V3 in zone N) is left
  out of list, search, page and relations, on every door. The docs class
  governs the docs pages (404 and no docs link otherwise, #340). The data
  class (`governs: data`) decides what data of the service may go to a
  connection and who sees it in BI ([data access](/architecture/data-access.md)):
  read only through `app::bundles::software_catalog::data_class::data_class`
  (V2 without an entry or a value); a change is announced in the storing
  transaction to every `DataClassListener` (#369 suspends links), tests
  `the_data_class_governs_data_and_a_change_is_announced`,
  `no_value_counts_as_v2_and_the_data_field_decides`.
* Edit: `software_catalog.meta.update` (`PUT
  /api/catalog/{kind}/{namespace}/{name}/meta`) needs
  `software_catalog.manage` on the deciding unit (the owning team, else
  the team of the file's GitLab project, else the department) and, when
  the owning team changes, on the new one too. An edit that raises the
  entry's class above the zone answers that the entity is now hidden.
* Persons are named by RCH-02: a stakeholder person the viewer does not see
  shows as "person (not visible)" without id; an edit keeps those persons,
  so an editor never removes who they cannot see. The form offers every
  unit and the persons the editor sees.
* An owning team other than the team whose project holds the file is shown
  as a problem on the page (not refused: hand-overs happen).
* Two edits at once: the last save wins for the whole set (no merge); the
  E2E test edits from one project only for that reason.

# Changes as merge requests (#339) [V]

* The entity page offers a form to who may ask for a change: the entity
  is read from a GitLab project and the viewer holds
  `software_catalog.manage` on the deciding unit (as for the extra
  information). The fields come from the kind's rules
  (`change::editable`): title, description, tags, links, the kind's
  required text fields (an API's `definition` stays in the file) and
  every reference field; references are suggested from the catalog.
* `software_catalog.change` (`POST
  /api/catalog/{kind}/{namespace}/{name}/changes`, `202`) takes only the
  changed fields. The edit is applied to the stored document and checked
  by the same rules that read files; a field given as it stands keeps its
  spelling (references compared as Backstage does), unknown fields stay,
  an edit that changes nothing is refused. At most 20 changes per account
  and hour (`429`).
* The change is a row of `catalog_changes` and an outbox entry
  `gitlab.catalog.merge-request` in one transaction. The handler finds a
  merge request with the marker `<!-- ulb:CAT-<n> -->` on branch
  `catalog/<name>-<n>` (name reduced to `[a-z0-9-]`); else, if the branch
  does not exist, reads the file on the default branch now, applies the
  edit to its document (other documents keep their values) and commits it
  on the new branch from the default branch (commits API, one action);
  then opens the merge request, which names the account that asked. A
  repeated delivery makes nothing twice. A 5xx or 429 is retried; a
  project without default branch or file, or a file that no longer takes
  the edit, marks the change `failed` with the reason.
* The platform never merges and never writes to the default branch. The
  catalog's read (every 15 minutes) also asks for the state of open merge
  requests; after the merge the next read takes the new file.
* Demo: the demo file stands for the project of Team 1.1.1
  (`gitlab:9101`), so the lead of that team can ask for changes; without
  a GitLab they wait in the outbox.
* `demo:seed` holds an advisory lock for its whole run (one
  transaction): two Playwright workers seeding at once created the demo
  accounts twice (found here, test
  `demo_seed_holds_the_demo_lock_until_it_commits`).
* Not yet: new entities (a new file or document in a project the user's
  team owns) and editing annotations; both are follow-ups.

# TechDocs (#340) [V]

* An entity has docs when its annotation `backstage.io/techdocs-ref`
  says `dir:<folder>` (the folder of `mkdocs.yml` in the project the
  entity was read from) or `url:<web address>` (a site built elsewhere,
  only linked: [V] for the open owner point on prebuilt sites). Any other
  value, or a folder leaving the repository, is named as a problem.
* No MkDocs build in the image: `mkdocs.yml` gives `site_name`,
  `docs_dir` (default `docs`) and `nav` (without one: every page by
  path); Markdown is read with `pulldown-cmark` into a tree of 26
  allow-listed elements. Raw HTML stays text, never markup; links become
  pages of the same folder, anchors or `http(s)` addresses, nothing else;
  pictures only from the docs folder (png, jpg, gif, webp; no SVG).
  Depth and page size are bounded. The page renders the tree with React
  and the app's controls, headings one level down, anchor ids prefixed
  `doc-` so a heading never takes an id of the shell.
* The folder's file list (tree API, recursive) is kept in
  `catalog_doc_sites` and reread at most once a minute; page and picture
  contents in `catalog_doc_blobs` by Git object id, so each is read once.
  When GitLab does not answer, the last list is shown with a notice.
* `software_catalog.docs` (`GET .../docs?page=`) through REST and MCP;
  the page `/catalog/{kind}/{namespace}/{name}/docs`; pictures from
  `.../docs-pictures?path=` with `nosniff` and `sandbox` CSP. The entry
  must be shown (code class) and the docs class decides on its own: V3
  docs are a 404 in zone N, and the entry shows no docs link.
* Demo: the OPAC brings a small handbook as if read from `gitlab:9101`;
  the IIIF viewer links to a site built elsewhere. A test opens the docs
  of every demo entity that names some.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| C1 | Rights bypass through REST or MCP | Read-only commands, both doors compared; the switch blocks both and the pages | `mcp_answers_like_rest`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| C2 | YAML bombs and huge files fill the memory | Size, node (aliases counted), depth and document limits before and while building the tree | `aliases_count_every_node_they_stand_for`, `every_limit_refuses_with_its_own_error` |
| C3 | Script through YAML text or links | Text is shown as text (React); only absolute `http`/`https` URLs become links, others are listed as text | `only_absolute_web_urls_are_links`, `only_web_links_become_links_and_unknown_fields_are_named` |
| C4 | One repository takes over another's entity | A reference stays with the source that stored it first; a source only changes and removes its own | `a_source_replaces_its_own_entities_and_never_takes_another_ones` |
| C5 | A written file loses or changes data of a hand-written one | Unknown fields kept; canonical writer, round trip over generated files | `generated_files_round_trip_through_write_and_read`, `canonical_order_never_changes_a_value` |
| C6 | Reading arbitrary hosts or repositories (SSRF) | Only projects of linked teams on the configured instance, no URL input; only a Git object id from GitLab's answer goes into a path | `only_a_git_object_id_goes_into_the_blob_request`, `reading_needs_the_operator_and_a_gitlab` |
| C10 | A huge or hostile file from a repository | Size checked before and after decoding, then the YAML limits (C2); a file that does not read orphans, never half-stores | `a_blob_is_checked_before_it_is_read`, `a_broken_file_and_a_project_that_left_orphan_too` |
| C9 | Confidentiality leak: entries of V3 code or V3 docs in zone N, or V4 data | Three classes per entity (V4 refused for each); every door and relation leaves out an entry whose code class the zone does not admit, docs pages follow the docs class; persons named only to who sees them | `v4_is_refused_and_v3_code_is_hidden_in_zone_n`, `the_docs_of_an_entity_this_zone_does_not_admit_do_not_show`, `a_stored_information_class_becomes_three_confidentiality_classes`, `confidentiality_classes_are_data_of_the_definition`, `stakeholders_are_named_only_to_who_sees_them` |
| C11 | An editor removes stakeholders they cannot see, or moves an entity to a team they do not manage | Hidden persons kept on save; the key is needed on the old and the new owning team | `an_edit_keeps_the_persons_the_editor_does_not_see`, `editing_needs_the_key_on_the_owning_team` |
| C7 | Merge requests in repositories the user may not manage, or in masses | Only the project the entity was read from, base always its default branch; `software_catalog.manage` on the deciding unit on every door; 20 per account and hour; the platform never merges | `only_who_manages_the_owning_team_asks_for_a_change_on_every_door`, `changes_are_limited_per_account_and_hour`, `a_change_becomes_branch_commit_and_merge_request` |
| C12 | YAML or branch injection through the form | The YAML is written by the platform's writer from checked values, never from form text; branch names only `[a-z0-9-]` from the entity name | `the_file_is_rewritten_with_only_its_document_changed`, `a_branch_name_is_made_of_the_entity_name_only` |
| C8 | Script or tracking through Markdown docs from repositories | Allow-listed element tree, raw HTML as text, links only to the docs folder or `http(s)`, pictures served inert (`nosniff`, `sandbox`), no SVG; ids prefixed | `every_known_attack_ends_as_text`, `no_raw_html_element_is_ever_markup`, `links_resolve_inside_the_docs_folder_only`, `a_picture_of_the_docs_is_served_inert` |
