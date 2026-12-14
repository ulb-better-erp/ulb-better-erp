---
type: Policy
title: Migrations
description: Migration IDs, append-only rule, order after the last release, hotfix rule, CI upgrade test and the start guard; ported from nova-imperium.
tags: [migrations, database, ci, release, stability]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T07:30:00Z }
sources:
  - id: owner-0705
    resource: thread "Add changelog view with reasons", 2026-12-09 07:05 UTC
    title: "Und Migrationen etc. müssen stabil laufen. Auch hier schau wie es Nova macht mit id."
  - id: reference
    resource: https://github.com/nova-imperium-game/nova-imperium/blob/0357cf0/okf/ops/testing/migrations-and-ratchet.md
    title: nova-imperium, append-only migrations (read 2026-12-09); log entries 2026-11-15 migration IDs, 2026-11-16 release rule and files
---

# Requirements

Owner: migrations must run stably, with IDs as in the reference
([owner-0705]). The rules below port the reference to Laravel for Rust and
PostgreSQL; decided by Claude under the owner's delegation **[D]**.

| ID | Rule | Reference | Check |
|---|---|---|---|
| MIG-01 | A migration's ID is its file stem `YYYY_MM_DD_HHMMSS_<name>` (UTC time, `<name>` a-z, 0-9, `_`, at most 64 characters); the framework runs them in ID order and records the ID in the table `migrations`. One migration per file. | `20261114T1830-guild-ranks` (D1) | `cargo xtask check-migrations` |
| MIG-02 | Append-only: a migration on the base of a pull request or in the last release keeps its ID and its file byte for byte; it is never moved, renamed or removed. | job "Migrations append-only" | same |
| MIG-03 | A migration that is new against both the base and the last release sorts after the newest migration of that release (newest CalVer tag of all refs, version-sorted). Unreleased migrations may merge in any order. | "Streng ab Release", 2026-11-16 | same |
| MIG-04 | A `hotfix/**` branch brings no new migration, so production always runs migrations in ID order. | O19 | same |
| MIG-05 | CI: a fresh database migrates; a second `migrate` runs nothing; the database of the last release with demo data upgrades to the pull request's code. | upgrade test from the last release | CI job "Migrations" |
| MIG-06 | At start and in `migrate`: a database that recorded an ID the binary does not know refuses (no downgrade); only one process migrates at a time (PostgreSQL advisory lock). | refuses unknown IDs; `BEGIN IMMEDIATE` | `tests/migration_guard.rs`; E2E job start step runs `migrate:safe` twice at once; `cargo xtask compose-limits` refuses a service that runs `migrate` directly |
| MIG-07 | **[U]** Every new migration has an upgrade test on real data, named by its ID. | "Upgrade-Test Pflicht", 2026-11-16 | issue, `idea` |
| MIG-08 | A checked backup before migrating: outside `APP_ENV` `local` and `testing`, `migrate:safe` refuses a database with data and pending migrations without `--backup-dir` (#179); with it, the backup is taken and checked first, and no migration runs when it fails. | backup before migrations | `require_backup` unit test in `src/migrations/mod.rs`; `tests/backup.rs` (`migrate_safe_*`); `cargo xtask compose-limits` refuses a service that runs `migrate:safe` without `--backup-dir` |

The three framework migrations `0001_01_01_00000N_*` keep their IDs
(released layout of the skeleton); the format check names them as known
exceptions.

# Migration guard (MIG-06) [D]

* Deployments run `ulb migrate:safe`, never `migrate`: it takes the
  PostgreSQL advisory lock `0x00756c625f6d6967` ("ulb_mig") in a
  transaction, refuses a database with an unknown recorded migration, and
  runs the binary's own `migrate --force` as a child meanwhile (the
  framework's migrator is not public in laravel-rust 0.2). A second
  `migrate:safe` waits and finds nothing pending.
* Every boot (server, worker, any command) checks the table `migrations`
  against the binary and refuses a database migrated by a newer version.
  A database that cannot be reached yet is left to the framework.
* Code: `src/migrations/`.

# How to add a migration

1. File `database/migrations/<UTC now as YYYY_MM_DD_HHMMSS>_<what>.rs`;
   the framework includes it, no list to edit.
2. Never edit a migration that is on `main`: add a new one.
3. A change that cannot be undone (dropping data) needs the owner's word in
   its issue.
