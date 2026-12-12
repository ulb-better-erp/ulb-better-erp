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

# Planned abuse checks

Completed as the section "Abuse potential" with named tests by the first
slice that adds the crate (`cargo xtask abuse-tests`):

* Script and HTML in YAML or Markdown from repositories: shown as text,
  Markdown sanitised with an allow-list (generic test over tags and
  attributes not allowed).
* YAML bombs and huge files: size and alias limits before parsing.
* Reading arbitrary hosts or repositories (SSRF): only projects of linked
  teams, no URL input.
* Merge requests in repositories the user may not manage, or in masses:
  `software_catalog.manage` on the owning unit through web, REST and MCP
  (parity), rate limit per user; GitLab review stays the gate.
* Information classes: docs and entities of V3 repositories only in zone
  V3; graph leaves out what the reader may not see.
