---
type: Specification
title: Repository layout, core and feature bundles
description: The Laravel application at the root, the framework-free core, one Laravel package crate per feature bundle, and how this keeps merge conflicts low.
tags: [architecture, layout, bundles, merge-conflicts]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:30:00Z }
sources:
  - id: laravel-structure
    resource: https://laravel.com/rust/docs/structure
    title: Laravel for Rust - directory structure (read 2026-12-08)
  - id: laravel-packages
    resource: https://github.com/laravel/rust-framework/blob/eb0a7ab/docs/packages.md
    title: Laravel for Rust - package development
---

# Decisions

* **[E]** Small core and big feature bundles with dependencies between
  them (owner, project goal 2026-12-08).
* **[E]** Laravel for Rust is the framework for backend and web client,
  although it is beta (owner, 2026-12-08).
* **[V]** Layout:

| Path | Content |
|---|---|
| `/` (`Cargo.toml` package `ulb-better-erp`, lib `app`) | The Laravel application from the skeleton: `src/app.rs` configures it, `src/bundles/` holds the bundles' glue, `database/`, `resources/` (Inertia, React, TypeScript), `tests/` |
| `crates/core` (`ulb-core`) | Framework-free core: the `Bundle` contract (key, dependencies) and `resolve`, the deterministic start order; fails on duplicate, invalid key, missing dependency, cycle. Confidentiality classes V1 to V4 (`InformationClass`, `Zone`, `Classified`, `Definition`) and the V4 flag (`FlagState`), see [zones](/architecture/zones.md) |
| `crates/bundles/<key>` (`ulb-bundle-<key>`) | The framework-free part of a feature bundle (rules, mapping, clients behind traits) and its tests, like `crates/core`; its `load.json` (load test) |
| `src/bundles/<key>.rs` or `src/bundles/<key>/` | The Laravel glue of a feature bundle in the application crate: models, migrations (`database/migrations/`), commands and views registered with `inventory::submit!`, its `BundleEntry` **[D]**, see "First bundle" below |
| `crates/xtask` | Repository checks: `cargo xtask check-changes`, `check-classes`, `check-log`, `mutation-gate` |
| `e2e/` | Playwright tests against the running application |
| `tools/<name>/` | Planned **[V]**: TypeScript packages outside the Rust build, each with its own `package.json` and CI job |
| `okf/` | Decisions (this bundle) |
| `changes/` | Changelog fragments (German) |

* **[V]** Bundle rules:
  * A bundle crate depends on `ulb-core` and not on `laravel-rust`
    (framework-free, see "First bundle"); it uses another bundle only
    through that bundle's public API and only if it declares it in
    its `BundleEntry::depends_on`.
  * The core holds only what at least two bundles need; a rule stays in its
    bundle until a second bundle needs it (as pattern 1 of the reference).
  * Every bundle outside the core gets an on/off switch per instance and
    per space: the registry's `BundleEntry` and switches
    ([registry](/architecture/registry.md)).
  * Key: 4 to 32 characters of `a-z`, `0-9`, `-` (enforced by
    `resolve`).

# First bundle: where the glue lives [D]

Decided by Claude on 2026-12-10 when the first three bundle slices (#18,
#30, #33) started at the same time; the owner can override it.

* **Problem:** the registry types a bundle registers (`Command`, `Call`,
  `Views`, `BundleEntry`, `CommandSpace`) and everything a command needs
  (the `User` model, roles, spaces, the event log) live in the application
  crate. The application depends on a bundle crate, so a bundle crate
  cannot depend back on them: a "bundle = Laravel package" crate cannot
  register a command.
* **Decision:** a bundle is split like every core part already is
  (`crates/core/src/org.rs` plus `src/org/`): the framework-free logic in
  `crates/bundles/<key>` (`ulb-bundle-<key>`), the glue in the application
  module `crate::bundles::<key>`. The glue registers itself with
  `inventory::submit!`; because it is a real module of the application,
  the binary links it, so no generated provider list is needed and the
  registry's start check, switches and REST/MCP parity apply unchanged.
  Migrations stay in `database/migrations/` (one new file each), pages in
  `resources/js/pages/<key>/`.
* **Shared lines:** the module lines `pub mod <key>;` in the inline module
  `bundles` of `src/lib.rs` (a central list) are declared one wave ahead
  in a declare pull request with comment-only stubs `src/bundles/<key>.rs`;
  wave 1 (chat, files, gitlab-sync, mail-gateway, workflows) is declared,
  and the rest of build step 3 (approvals, sla-workflows, tickets), and
  software-catalog (#335), and bi-platform (#373). Since #43 (2026-12-15)
  every bundle of the table in [bundles](/architecture/bundles.md) is
  declared, so no further declare pull request is needed for them.
  A slice replaces its stub and adds the dependency line
  `ulb-bundle-<key> = { path = "crates/bundles/<key>" }` to the root
  `Cargo.toml` (sorted; parallel slices rebase, `Cargo.lock` is
  regenerated, never hand-merged).
* **Alternative not taken:** moving the registry, `User` and the core glue
  into a library crate that bundles depend on: a large move of merged code
  with no gain for the first slices. Revisit when a bundle must be built
  without the application (not planned).

# Merge conflicts

* **[V]** The workspace lists `crates/bundles/*` by glob: a new bundle
  does not touch the workspace list.
* **[V]** Every bundle owns its migrations, routes, views and pages inside
  its crate, so two bundle PRs touch disjoint files.
* **[V]** Changelog fragments and log entries are one new file each.
* Remaining shared lines (conflict hotspots), one line per bundle, sorted
  by key so parallel additions land on different lines:
  * the dependency line in the root `Cargo.toml`;
  * the module line in `src/lib.rs` (declared ahead, see above);
  * `Cargo.lock` (regenerate, never hand-merge).

# Where Laravel for Rust and the bundle layout disagree

Superseded for now by "First bundle" above: bundles are no Laravel
packages, so the provider points below apply only if that changes.

* **[U]** The framework documents one application crate; Cargo workspaces
  are not mentioned in its guides. The packages guide shows external crates
  added with `cargo add --path`, which is what a workspace member is.
  Verified only by building this scaffold, not by a bundle yet.
* Laravel discovers commands, listeners, jobs and config sections by
  attribute only in the `app` crate; a package registers them in its
  `ServiceProvider` (`config.discover(env!("CARGO_CRATE_NAME"), env)`).
* Providers run in the order added; Laravel does not know dependencies. The
  app therefore resolves the order with `ulb_core::resolve` and fails to
  start on a missing dependency **[V]**; not wired yet, it comes with the
  first bundle.
* Authentication guards can only be registered by the application, not by
  a package (packages guide): login stays in the application crate.
* Package migrations: registered by the provider (`migrations()`); how
  they order against the application's migrations is unverified **[U]**.
* Inertia pages of a bundle: the frontend build (`vite.config.ts`) is
  at the root; how a bundle ships its React pages is open **[U]**
  ("Building assets with Vite" in the packages guide is the starting
  point).
