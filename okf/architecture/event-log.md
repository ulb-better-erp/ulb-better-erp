---
type: Architecture
title: Event log per artifact
description: Append-only history of every artifact - who, what, when (in its source and when recorded), before and after - refused by the database on change; read through REST and MCP by viewers of the artifact, values only by viewers of the scope at event time (issues 12, 148).
tags: [architecture, core, events, audit, history, gitlab, metrics]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T21:30:00Z }
sources:
  - id: requirements
    resource: /requirements/source-2026-12-08.md
    title: Anforderungen_Stakeholder-Plattform.md, WI-04 (owner upload, 2026-12-08)
  - id: issue-12
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/12
    title: "core: Event log per artifact"
  - id: issue-148
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/148
    title: "core: History shows values only within the rights at event time"
---

# Requirements

| ID | Requirement | Marker |
|---|---|---|
| WI-04 | History of an artifact; metrics need a reliable event source; GitLab changes keep their time stamp | [E] |

# Event [D]

* One event per change of one artifact (typed ID, [references](/architecture/references.md)):
  actor, action, source, `occurred_at`, `recorded_at`, `before`, `after`,
  and `fields`, the top-level fields whose value differs.
* Actor: an account, an external person known only to the source (such as
  a GitLab user without an account here, by name) or the system.
  Who sees an actor's name (RCH-02, also for external persons and their
  links to accounts, #207; person fields in `before`/`after`, #208):
  [roles](/architecture/roles.md).
* External names and IDs: printable, trimmed, no control characters and no
  invisible format characters (bidi controls, zero-width, BOM), so a name
  from another system cannot spoof another in the history.
* Action: dotted lower-case key such as `status.changed`, at most 64
  characters. Source: `platform`, `gitlab` or another key of 2 to 32
  characters.
* `recorded_at` comes from Laravel's clock. The platform's own events have
  no time of their own (`occurred_at` = `recorded_at`); an external source
  must give its time stamp, which may lie at most 5 minutes ahead of the
  recording time (clock drift). Metrics on GitLab work items use
  `occurred_at` (WI-04 assessment).
* An external source may give its own ID of the change (`external_id`,
  such as a GitLab note or event ID, at most 128 characters).
  `(source, external_id)` is unique: a repeated sync stores the change
  once and `append` returns the stored event, so metrics do not count it
  twice. Platform events have no external ID. Test:
  `a_repeated_gitlab_sync_stores_a_change_once`.
* Refused: an unregistered type prefix, `before` equal to `after`, a side
  over 64 KiB of compact JSON, an external actor on the platform source,
  a time stamp outside the calendar.
* Rules: `ulb_core::events` (`crates/core/src/events.rs`, mutation floor
  90 % as an audit file); storing: `app::events::log::append`.

# Append-only [D]

* Table `artifact_events`; a PostgreSQL trigger refuses every UPDATE,
  DELETE and TRUNCATE, so no query of the application (model code or raw
  SQL) changes history. Tests: `tests/events.rs`
  (`the_database_refuses_*`, `the_model_cannot_delete_an_event_either`).
* [U] DDL by the table's owner (`DROP TRIGGER`, `ALTER TABLE ... DISABLE
  TRIGGER`, `DROP TABLE`) is stopped by the roles since #147: the server
  and the worker connect as a login of `ulb_runtime`, which owns nothing
  and holds only `SELECT` and `INSERT` on `artifact_events`
  ([database roles](/ops/database-roles.md)). Tests and the local
  development server still connect as superuser.
* `actor_id` has no foreign key: the log outlives a deleted account, and a
  cascade would be an UPDATE the trigger refuses.
* Nobody appends through REST or MCP: bundles call `append` in their own
  code when an artifact changes, so a user cannot forge history. Test:
  `nobody_can_write_events_through_rest`.
* [D] Erasure of personal data (GDPR art. 17) in old events: **redaction
  in place by one privileged database function**, not crypto-shredding.
  * Built in #149 (migration `add_artifact_events_redaction`). The
    `SECURITY DEFINER` function `artifact_events_redact(event, fields,
    blank_actor, reason, actor_id, recorded_at)` runs as the table's owner
    and is the only way past the trigger: it sets a transaction-local
    flag, replaces the named top-level fields of `before`/`after` with
    `"[gelöscht]"`, may blank `actor_name`, and leaves id, artifact, actor
    account, action, source, external ID, times and `fields` untouched.
    The trigger lets an UPDATE through only with the flag, as the owner,
    with those columns unchanged, every changed value of `before`/`after`
    equal to `"[gelöscht]"` (same keys) and `actor_name` unchanged or NULL;
    so even the owner with the flag cannot forge values. The function names
    every table with its schema and searches `pg_temp` last (no stand-in by
    a temporary table) and refuses a call that changes nothing.
  * Every redaction appends an event `redacted` (source `platform`, the
    redacting account or the system; `fields` = the named fields;
    `after` = event ID, reason, whether the name was blanked; no values),
    in the artifact's current scope (#148) and under the artifact's lock,
    so the continuity check still sees every move. The redaction never
    changes an event's `scope`.
  * Roles: `ulb_maintenance` may execute the function, nobody else
    (`REVOKE ... FROM PUBLIC`); `ulb_runtime` is the runtime role of #147.
    The migration creates both (NOLOGIN) when its account may create
    roles; otherwise the deployment creates them before migrating, and the
    migration fails without `ulb_maintenance` (no silent missing grant).
    `redact` gives the caller its own role back afterwards (not
    `RESET ROLE`, which could widen rights to the login role).
  * Operators run `events:redact <event> --field <f> ... --reason <text>
    [--blank-actor-name] [--by <account>]`; it takes the role
    `ulb_maintenance` for the one call, so it works only with a database
    account that is a member of that role. Rules: `ulb_core::events::Redaction`
    (reason 10 to 500 printable characters, at most 64 fields, accounts or
    the system only). The reason holds a file number, no personal data.
  * Tests: `tests/events_redaction.rs` (values replaced and history kept,
    actor name blanked, refusals change nothing, the flag alone does not
    open the table, runtime role gets "permission denied", maintenance
    role cannot UPDATE directly, DELETE still refused, console command).
  * Since #147 the application connects as a login of `ulb_runtime`: it
    can neither set the flag usefully (no `UPDATE`) nor run the function;
    `events:redact` runs with an account that is a member of
    `ulb_maintenance` (in Compose the owner, `docker compose run --rm
    migrate events:redact ...`). Checks: `tests/runtime_role.rs`,
    `tests/sql/runtime-role-check.sql` in the Compose smoke.
  * Reason: the bundles decide which fields hold personal data, so a key
    per data subject (crypto-shredding) would need encryption in every
    bundle, break JSON queries and metrics, and still leak through
    `fields`; pseudonymisation by a separate key only protects the actor,
    which is an account ID already. Redaction keeps history, counts and
    times for metrics (WI-04) and removes only the values.

# Reading [D]

* Command `events.history` (`GET /api/events/{reference}`, MCP tool of the
  same name, [registry](/architecture/registry.md)): newest recorded first
  (by event ID), 50 per page, `before=<event id>` for the next page. An
  event synced late from GitLab comes before older recordings even if it
  happened earlier; `occurred_at` tells when it happened.
* Visible only to whoever sees the artifact, as its resolver decides; a
  hidden, unknown or malformed ID answers the same 404. Test:
  `a_hidden_artifact_keeps_its_history_hidden`.
* Values follow the scope at event time: see the next section (#148).
# Scope at event time [D] (#148)

Problem: when an artifact moves from a closed scope (a space, a unit, a
class) into an open one, its earlier states would become visible with it.

* **Scope**: a key the artifact's type defines, such as `space:12` or
  `unit:4/v2`: 1 to 64 characters of `a-z`, `0-9` and `:-_./`, a letter
  first. Whatever decides who sees the artifact (space, unit, class) is
  part of the key; the core only compares keys.
* A type with scopes registers `ScopedType { prefix, visible }` in its own
  file (`inventory::submit!`, `app::events::log::scopes`). `visible`
  answers which of the asked keys the viewer may see today. Every event of
  such a type names the scope the artifact is in (`NewEvent::scope`);
  every event of a type without scopes names none. Otherwise `append`
  refuses (`ScopeMissing`, `NoScopes`).
* **Move**: `scope.changed` with `before = {"scope": old}`,
  `after = {"scope": new}` (more fields allowed, such as the class); the
  event belongs to the old scope. Helper `app::events::log::moved`.
* **No silent move**: `append` compares the new event's scope with the
  scope the artifact is in after its last event (`scope_after`, the new
  scope of a move); a different scope is refused (`MovedWithoutEvent`).
  So a bundle that forgets the move event cannot store anything in the new
  scope. A repeated GitLab sync is answered from the stored event before
  this check, so it stays harmless after a move.
* **Reading**: who sees the artifact sees every event's actor, action,
  source, times and `fields` (the changed field names, as #148 asks);
  `before`/`after` only if `visible` admits the event's scope, otherwise
  both are `null` and `values_hidden` is `true`. The scope key itself is
  not in the answer, so a hidden scope's ID does not leak. A move's values
  (the old and new key) count as the old scope's.
* **Rights of today on the scope of then** [D]: rights are not historised
  (roles #9 keep no history), so "could see at event time" is read as "may
  see today the scope the artifact had then". Whoever lost access to the
  old scope loses its values (stricter); whoever gained access to it sees
  them, as they would see that scope's artifacts anyway.
* **Fail closed**: an event without scope of a scoped type (stored before
  the type had scopes) and a scoped event of a type without scopes show
  no values (`ulb_core::events::values_visible`).
* **One writer per artifact** [D]: `append` takes
  `pg_advisory_xact_lock(148, lock_key(id))` (FNV-1a of the ID) before the
  continuity check and holds it until the caller's transaction ends, so a
  move and an event in the old scope cannot both pass. Inside a bundle's
  transaction `append` runs as a savepoint, so the bundle's own change and
  the event are serialised together. Tests: `an_append_waits_for_the_lock_of_its_artifact`
  (another session holds the lock, the append waits until it is free; it
  fails when the lock is removed), `another_artifact_does_not_wait`,
  `the_lock_key_is_fnv_1a_of_the_id`.
* Field names stay visible on purpose (#148 acceptance); a bundle whose
  field names are themselves confidential keeps them out of `before` and
  `after` of a lower scope.
* Tests: `crates/core/src/events_tests.rs` (move rules, continuity,
  `values_visible`, scope keys), `tests/events.rs`
  (`values_show_only_to_viewers_of_the_scope_at_event_time` with REST and
  MCP parity, `a_move_nobody_recorded_is_refused`,
  `a_scoped_type_needs_a_scope_and_other_types_take_none`,
  `a_repeated_sync_after_a_move_still_returns_the_stored_change`,
  `an_event_without_a_scope_of_a_scoped_type_shows_no_values`,
  the lock tests above,
  `every_scoped_type_names_one_registered_artifact_type`).

# Class and place

* Class: event rows are V2 like the artifacts of zone N; a V3 artifact's
  events live only in the database of zone V3 ([zones](/architecture/zones.md)).
* No page yet: the history view comes with the first artifact page of a
  bundle (work items), with its Playwright test.

* Place: `src/events/log/` beside Laravel's own event classes in
  `src/events/`; `src/lib.rs` is a central list, and `events` already
  stands there.

# Abuse potential [V]

* Forged history: no write door; database refuses changes (owner DDL: [U]
  above). Spoofed names: invisible characters refused.
* Double counting: unique external ID per source.
* Leak through history: same visibility as the artifact, same 404; values
  only within the scope at event time; scope keys not shown.
* Silent move into an open scope: refused by the continuity check.
* Flooding: 64 KiB per side; the callers are bundle code, not users.
