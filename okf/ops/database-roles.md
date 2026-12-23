---
type: Policy
title: Database roles
description: The owner migrates, the application runs as a login of ulb_runtime that owns nothing; which rights it holds and how the checks prove it (#147).
tags: [ops, database, postgresql, roles, security, event-log]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T03:20:00Z }
sources:
  - id: issue-147
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/147
    title: "delivery: database runtime role without table ownership"
---

# Why

The append-only trigger of `artifact_events` (WI-04,
[event log](/architecture/event-log.md)) stops `UPDATE`, `DELETE` and
`TRUNCATE`, but not the table's owner: the owner can disable or drop the
trigger, or drop the table, and so forge history. So the account that
runs the server and the worker must own nothing.

# Roles [V]

| Role | Login | Owns | Rights |
|---|---|---|---|
| migrating account (`ulb` in Compose, `POSTGRES_USER`) | yes | every table, sequence, function | runs `migrate:safe`, the seeders and operator commands such as `events:redact` |
| `ulb_runtime` | no | nothing | `SELECT, INSERT, UPDATE, DELETE` on every table and `USAGE, SELECT, UPDATE` on every sequence of `public`, except `artifact_events` (`SELECT, INSERT`) and `migrations` (`SELECT`) |
| `ulb_app` (runtime login) | yes | nothing | member of `ulb_runtime` only; no superuser, no role or database creation |
| `ulb_maintenance` | no | nothing | executes `artifact_events_redact` only |

* Migration `grant_runtime_role` grants the rights and sets default
  privileges of the migrating account, so every later table and sequence
  gets them; a later append-only table revokes `UPDATE` and `DELETE` in
  its own migration. A table counts as append-only when a trigger function
  named `*_append_only` guards it; `tests/runtime_role.rs` then expects
  only `SELECT` and `INSERT` (it found `v4_flag_audits` still holding
  both, revoked 2026-12-16). `ulb_runtime` and `ulb_maintenance` are created by
  `add_artifact_events_redaction` when the migrating account may create
  roles, else by the deployment before migrating; without them the
  migrations fail.
* `migrate:safe --runtime-login ulb_app --runtime-password-file FILE`
  creates or renews the login after the migrations (also
  `db:runtime-login`): it sets `LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOREPLICATION NOBYPASSRLS INHERIT`, takes away every other membership
  and refuses a login that owns anything.
* Compose: `secrets:init` writes `runtime_db_password` and
  `runtime_database_url`; `migrate` and `migrate-v3` create `ulb_app`;
  `app`, `worker`, `app-v3` and `worker-v3` use `runtime_database_url`.
  `seed` keeps the owner. Helm follows the same split when it comes.
* Tests and the local development server still connect as superuser.

# Checks

* `tests/runtime_role.rs`: the exact rights of `ulb_runtime` on every
  table (a new table without the default privileges fails), the forbidden
  statements as `ulb_runtime`, and the runtime login (only member of
  `ulb_runtime`, cannot drop the log).
* `tests/sql/runtime-role-check.sql`, run by the CI job "Docker image" as
  the real runtime login of zone N (minimal and demo) and of zone V3: not
  superuser, no table owned, `DISABLE TRIGGER`, `DROP TRIGGER`, `DROP
  TABLE`, `UPDATE` and `TRUNCATE` on `artifact_events` refused.
