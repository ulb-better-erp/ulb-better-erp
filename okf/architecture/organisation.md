---
type: Architecture
title: Organisation units and institutes
description: The organisation tree with levels as data, institutes as isolated domains, visibility, central and decentral editing, releases, and the commands (REST and MCP) of core slices #7 and #119.
tags: [architecture, core, organisation, institutes, visibility]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T19:00:00Z }
sources:
  - id: issue-7
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/7
    title: "core: Organisation units and institutes"
  - id: owner-16-40
    resource: owner message in the project thread
    title: "Owner, 2026-12-08 16:40 UTC: institutes have their own users; data is edited centrally and decentrally"
---

# Model

* **[E]** The whole library and its institutes work in the platform; the
  institutes have their own users; data is edited centrally and
  decentrally (ORG-01, Q12 in [Open points](/open-points.md)).
* **[D]** One tree with exactly one root, the organisation itself (not two
  roots, not a tenant level above it; C17 in
  [Conflicts](/requirements/conflicts.md)). Reason: one root makes "the
  level above sees everything below" a single rule. A unique partial
  index allows one row without a parent; `OrgTree::new` refuses several
  roots, cycles, unknown parents and unknown levels.
* **[D]** Levels are rows (`org_unit_kinds`), not code: key, German
  label and two flags. GEN-01: another organisation brings its own levels.
  * `isolated`: the unit's subtree is a domain of its own (an institute).
  * `owns_services`: units of this level may own a service. GRD-11 (a
    service belongs to exactly one team) is a single non-null owner column
    in the service catalogue (#92) checked with
    `OrgTree::check_service_owner`.
* **[D]** A user may belong to several units (`org_unit_members`).
* The rules are pure functions in `crates/core/src/org.rs`
  (`ulb_core::org`); the application loads the rows into an `OrgTree`
  per request (a few hundred rows even for a large organisation).

# Visibility of data owned by a unit [D]

Decided under the owner's delegation (Q12): an institute sees only its own
data, the level above sees everything below, sharing only by explicit
release. Made precise as `OrgTree::can_see`; a member of unit V reads data
of unit X when one holds:

1. X lies in the subtree of V (central view from above);
2. X and V have the same domain: the nearest isolated ancestor, or the
   root when there is none (colleagues of one institute, or of the
   central part, see each other's data);
3. a release (`org_unit_shares`) gives the subtree of X's releasing unit to
   a subtree that contains V. A release goes one way and is withdrawn by
   deleting it.

Everything else is invisible, and invisible means `404`, so another
institute does not even learn that a record exists. Roles (#9) narrow
this; they never widen it. Confidentiality classes (#6, zone V3) apply on
top.

* **[D]** The organisation chart itself (names, levels, hierarchy) is
  readable by every signed-in user: it is intranet information (V2), and
  a release needs the target's id. Members and releases are data of a
  unit and follow the rules above.
* **[D]** Who works in which unit is directory data (V2), not personnel
  data (V3). If #6 classifies it as V3, the members endpoints move to the
  V3 zone.

# Editing [D]

* Rights come from roles (#9, [Roles and permissions](/architecture/roles.md)):
  a key held for unit V covers V and everything below it. So a lead of the
  root edits centrally, a lead of an institute edits inside it
  (decentral), and seeing is not editing. Membership gives sight, never
  rights. The interim manager flag of #7 (`org_unit_members.manages`) is
  gone; a migration turned every flag into the role "Leitung (Org-Flag)".
  Keys (`src/org/permissions.rs`): `org.units.manage`, `org.units.isolate`
  (create or move an isolated unit), `org.members.manage`,
  `org.shares.manage`, `org.people.view`, `org.kinds.manage` (root only).
* A central lead may also release an institute's data, because the level
  above manages everything below (central editing).
* A move needs the right on the unit and on the new parent and must keep
  a tree (`OrgTree::check_move`: never the root, never into its own
  subtree). Writes run under one transaction-level advisory lock, so two
  concurrent moves cannot build a cycle together.
* Only units without sub-units, members and releases are deleted (`409`
  otherwise); the root never.
* The API never creates a root; the seeder `organisation` (generic demo
  data) or the console does. New levels only by members of the root,
  because a level can change visibility.
* The level of an existing unit is fixed; to change it, create a new unit.

# Interfaces

Registry commands (`src/org/commands.rs`, names `org.<area>.<action>`), each a
REST route under `/api/org` and an MCP tool with the same checks;
signed-in users only:

| Method and path | Who |
|---|---|
| `GET /kinds`, `GET /units`, `GET /units/{id}` | every signed-in user |
| `POST /kinds` | `org.kinds.manage` at the root |
| `POST /units`, `PATCH /units/{id}`, `DELETE /units/{id}` | `org.units.manage` (+ `org.units.isolate` for an isolated level) |
| `GET /units/{id}/members` | own members, units it was released to, `org.people.view` (else `404`, RCH-02) |
| `POST /units/{id}/members`, `DELETE /units/{id}/members/{user}` | `org.members.manage`; removal keeps an administrator (`409`) |
| `GET /shares` | releases whose data the user can see |
| `POST /shares`, `DELETE /shares/{id}` | `org.shares.manage` on the releasing unit |

* **[D]** The routes run in the `web` group (session and CSRF token),
  because the `api` group is stateless and API tokens come only with #89.
  #89 mounts the same routes behind its token guard.
* **[D]** MCP (#119): every endpoint is a registry command of the core
  (no switch). `tests/org.rs` `rest_and_mcp_apply_the_same_checks` runs
  reads, writes, `can_see` (`404`), `can_manage` (`403`), `409` and `422`
  through both doors.
* No page yet: the shell (#15) brings the layout; a page for the chart and
  its Playwright test come with the first organisation view.

# Abuse potential [V]

* Rights bypass through REST: every check runs on the server with the tree
  loaded in the same request; feature tests cover guests, users without a
  unit, foreign institutes, and moves out of the managed subtree.
* Information leak between institutes: invisible members answer `404`.
* Privilege by membership: adding a member needs `org.members.manage`,
  creating an isolated sub-unit `org.units.isolate` (#9); membership never
  gives rights.
* Persons: the level above sees no persons of the units below without
  `org.people.view` (RCH-02, #9); a test per view in `tests/roles.rs`.
* Races: every write runs under one PostgreSQL advisory lock
  (transaction level), checks included.
