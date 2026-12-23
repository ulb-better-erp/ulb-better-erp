---
type: Policy
title: Demo data, maintenance and backup
description: Every bundle and core part brings a demo set loaded only by `ulb demo:seed`; the operator commands of the scratch image; how PostgreSQL is backed up, checked and restored.
tags: [ops, demo, seed, backup, restore, maintenance, cli, postgres]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T12:30:00Z }
sources:
  - id: owner-1133
    resource: project chat, 2026-12-10 11:33 UTC
    title: "Jedes Feature, jede Komponente bringt einen Demo-Datensatz mit ... nicht so, dass der Produktionsdocker das immer automatisch hat, sondern ... irgendeinen Befehl ... Wartungsaufgaben ... Backup-Konzepte ... Guck dir das bei Nova Imperium an ... Postgres"
  - id: nova
    resource: https://github.com/nova-imperium-game/nova-imperium (docs/operations.md, okf/log/2026-12-02-nova-commands-a.md, okf/log/2026-11-10-backup-before-migrations.md)
    title: Nova Imperium - operator commands `nova ...` in a scratch image, verified backup before every migration, fail-closed migrations
  - id: pg-backup
    resource: https://www.postgresql.org/docs/current/backup.html
    title: PostgreSQL - Backup and Restore (SQL dump, file system level, continuous archiving and PITR)
  - id: backup-guide
    resource: https://raw.githubusercontent.com/planetscale/database-skills/main/skills/postgres/references/backup-recovery.md
    title: Logical vs physical backups, PITR, verification, retention 7/4/12
  - id: pgbackrest-state
    resource: https://dev.to/jtorchia/pgbackrest-is-unmaintained-what-im-doing-with-my-postgres-backups-in-production-now-59ei
    title: pgBackRest without an active maintainer (2026); WAL-G plus a daily pg_dump as fallback
---

# Demo data

* **[E]** Every feature and every component brings a demo set, so a demo
  instance is filled; production never loads it on its own, only through
  an explicit command ([owner-1133]).
* **[D]** Contract: a `DemoSet` (`app::registry::demo`) registered with
  `inventory::submit!` next to the code it fills, like commands and
  permissions. Key: the bundle key, or `core-<part>` for a core part
  (`core-identity`, `core-org`, `core-roles`, `core-spaces`).
  `depends_on` names the sets whose records it uses; the order comes from
  `ulb_core::resolve`, the same rule as the bundles' start order.
* **[D]** Rules of a set: it runs again without harm (finds by a natural
  key, creates what is missing); invented names and `example.org`
  addresses only (GEN-01); no call to an outside system.
* **[D]** Command: `ulb demo:seed [--only a,b] [--password-file F]
  [--list]`. Refused unless `APP_ENV` is `local`, `testing` or `demo`
  (the same list as local accounts, because demo accounts sign in with a
  password), with no `--force` to get round it. Without `--password-file`
  the accounts it creates get a new random password, printed once; existing
  accounts keep theirs. `--only` adds the sets the named ones need.
* **[D]** Compose: the `seed` job of the demo profile runs `demo:seed`
  (it ran `db:seed --force` before); `docker compose logs seed` shows the
  password after the first `up`.
* **Checks** (`tests/demo.rs`, for all sets at once, so a new bundle cannot
  slip through):
  * every registered bundle has a demo set with its key; every set is a
    bundle or `core-<part>` and has a description;
  * `demo:seed` twice changes no row count of any table;
  * after `demo:seed` every table holds a row unless `demo-exempt.txt`
    names it with a reason; a named table must still be empty, so the file
    only shrinks (ratchet). A new table never goes into the file: its
    bundle or core part gets demo data instead.
  * the rows each set adds to each table are pinned, one file per set in
    `tests/fixtures/demo-rows/<set>.txt` (`table rows` per line; #345, per
    set since 2026-12-16 so a bundle edits only its own file): the test
    runs the sets one by one in run order, then `demo:seed` on top must
    change nothing; a set that loses or gains a row fails; after a
    deliberate change `DEMO_ROWS=write cargo test --test demo` rewrites
    them for review. `role_permissions` counts without the root roles
    Administration and Leitung, whose keys are compared with the
    `PermissionEntry` inventory instead (they grow with every bundle);
  * what a set promises to show is one SQL query per set in
    `tests/fixtures/demo-promises/<set>.sql` that answers `true` (values
    the row counts cannot see, such as a due date or which mail carries
    the attachment);
  * unit tests: order, missing dependency, environments.

# Operator commands (scratch image)

* **[E]** The image is `FROM scratch` with the own CLI `/ulb`
  ([Docker](/ops/docker.md)); every maintenance task is a `ulb` command,
  as `nova <command>` in Nova Imperium ([nova]).

| Command | What it does |
|---|---|
| `ulb demo:seed` | demo data (above) |
| `ulb backup:create [--dir D] [--keep N]` | consistent backup, checked after writing, newest N kept (default 7, `storage/backups`) |
| `ulb backup:verify PATH` | re-reads every file against the manifest; says whether this version can restore it |
| `ulb backup:list [--dir D]` | backups with time, version, tables, rows |
| `ulb backup:restore PATH` | loads a backup into an empty database migrated by this version |
| `ulb migrate:safe --backup-dir D` | backs up first when migrations are pending (Compose does this) |

# Backup

* **Why not `pg_dump` in the image [D]:** `scratch` has no `pg_dump`, and
  a copied `pg_dump` must match the server's major version. Nova Imperium
  copies its SQLite file; PostgreSQL needs a consistent snapshot instead.
* **[D] Logical backup in the binary:** on a connection of its own, one
  `REPEATABLE READ, READ ONLY` transaction (the consistent snapshot
  `pg_dump` takes, so the application keeps writing meanwhile), `COPY ...
  TO STDOUT` (text format) per table of the application schema, without
  generated columns. A backup is a directory
  `ulb-backup-<UTC time>` like `pg_dump --format=directory`: one
  gzip file per table and `manifest.json` (format `ulb-backup/1`, version,
  time, server version, applied migrations, per table its columns, rows
  and SHA-256 of the uncompressed data). The default storage disk (the
  bytes of the files bundle) goes along after the snapshot, numbered under
  `storage/` with path, size and SHA-256 in the manifest: a file is
  written before its row commits, so every row of the snapshot finds its
  file. Directory `0700`, files `0600`.
  It is written as `<name>.partial`, checked with `backup:verify`'s rule,
  and renamed only then; retention removes only finished backups.
* **[D] Restore:** only into a database that holds no row, and only when
  the backup, the database and this binary name the same migrations;
  otherwise the message says to restore with the version that made it and
  then update with `migrate:safe` (the normal update path,
  [migrations](/ops/migrations.md)). Tables load in foreign-key order in
  one transaction (a failure leaves the database empty), each `COPY` must
  load the manifest's row count, then every sequence is set past the
  largest restored id; the storage files are written after the commit and
  never over an existing file (refused before anything is loaded).
* **[D] Before migrations:** as in Nova Imperium ([nova]), `migrate:safe
  --backup-dir` writes a checked backup first when this version brings
  migrations the database has not recorded and the database was migrated
  before; when the backup fails, no migration runs. Compose passes
  `--backup-dir /app/storage/backups`, a volume `backups` (`backups-v3`
  in zone V3). Outside `APP_ENV` `local` and `testing`
  `migrate:safe` without `--backup-dir` refuses such a database (#179,
  MIG-08); `cargo xtask compose-limits` refuses a Compose service that
  runs it without the option.
* **Runbook (Compose):**
  * backup now: `docker compose run --rm migrate backup:create`
  * list or check: `docker compose run --rm migrate backup:list`,
    `... backup:verify /app/storage/backups/ulb-backup-...`
  * copy off the host: `docker compose cp` or the volume `ulb_backups`
    (3-2-1 below); keep `/run/ulb-secrets` in a separate backup.
  * restore the secrets volume with owner `65532:65532` (the app user
    that runs `secrets:init`), e.g. `tar --numeric-owner` or a `chown -R
    65532:65532` after the copy: `secrets:init` resets mode and group of
    every secret file at each start (#598) and stops the whole stack when
    a file belongs to another user, root included; its message names the
    file and its owner.
  * restore: stop `app` and `worker`, start an empty database (new volume
    `db`), `docker compose up migrate` with the image of the backup's
    version, then `docker compose run --rm migrate backup:restore PATH`,
    then start the current image (it migrates with a backup first).
  * **[U]** In Compose the storage disk (`/app/storage/app/private`) is
    not a volume yet, so uploads of the files bundle do not survive a
    container; once it is one, `migrate` mounts it too, so backups and
    restores reach the files.
* **Checks:**
  * `tests/backup.rs` on the demo data of every bundle: backup, empty the
    tables, restore, back up again: every table has the same rows and
    checksum (so a new table or bundle is covered without a new test);
    every stored file comes back byte for byte; every change to a table
    or storage file, a missing file and a broken manifest
    are caught, also by `backup:restore`; a restore never writes over rows
    and refuses other migrations; retention; `0600`/`0700`;
    `migrate:safe --backup-dir` backs up before pending migrations, not
    without them, and does not migrate when the backup fails.
  * CI job "Migrations" with the real binary (the tests' shared
    transaction cannot reach the snapshot path): demo data, backup,
    restore into a second database, second backup with the same
    checksums, second restore refused; after a release exists also the
    backup of `migrate:safe` on the upgrade from it.
  * Unit tests: load order and cycles, row counting across chunks,
    migration match, retention.
* **Beyond one host [U], for the production HA layout:** continuous WAL
  archiving with point-in-time recovery (WAL-G, or Barman; pgBackRest has
  no active maintainer in 2026, [pgbackrest-state]) as a sidecar of the
  database, plus the logical backup above as the portable fallback.
  3-2-1: three copies, two media, one off site; retention 7 daily,
  4 weekly, 12 monthly ([backup-guide]). A scheduled `backup:create` and an
  off-site copy are open: they need the owner's target storage.
