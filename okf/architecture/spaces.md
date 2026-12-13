---
type: Architecture
title: Spaces
description: Spaces (Räume) of teams with their services as sections, the confidentiality class of a space, the slots board, wiki, files and chat that bundles fill, the navigation, and the commands of core slice #10.
tags: [architecture, core, spaces, slots, confidentiality-classes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T20:15:00Z }
sources:
  - id: issue-10
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/10
    title: "core: Spaces"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| GRD-06, BRD-05 | Work in spaces like Stackfield, with board, wiki, files and chat per space | `ulb_core::space`, `src/spaces/` |
| BRD-05, R1 | [D] one space per team, the team's services as sections inside it | unique `spaces.team_id`, `space_sections` |
| CHT-08 | [D] the wiki lives in the team space | slot `wiki` |
| SEC-08 | A space is V1, V2 or V3; a V3 space exists only in zone V3; everything in it is V3 ([zones](/architecture/zones.md)) | `space::check_class` |
| G7 | A slot of a switched-off bundle is hidden ([registry](/architecture/registry.md)) | `space::visible_slots` |

# Model [D]

Decided by Claude under the owner's delegation; overridable.

* **Owner:** a space belongs to exactly one organisation unit whose level
  has `owns_services` (the team level, GRD-11). A team has at most one
  space (unique index). Other units (departments, institutes) get no
  space; they see the spaces of their teams through the organisation.
* **Sections:** a section is a named row in a space, unique per space
  regardless of case (unique index on `lower(name)`). The service catalogue (#92) attaches its services
  to sections; until then a section is just a name.
* **Class:** V1 or V2 in zone N, V3 only in zone V3, V4 never. Default V2.
  The class is only raised, never lowered: lowering would expose what is
  inside; moving content down goes through classified views (SEC-08) or a
  new space. The deployment's zone is fixed to N in
  `spaces::zone()` until the two-zone slice (#16) makes it a setting.
* **Rows:** `spaces` and `space_sections` are V2 (`Classified`); a V3
  space's rows exist only in the database of zone V3.
* **No delete yet:** spaces are created and renamed; deleting or archiving
  waits for the first bundle with content (board, wiki), which must decide
  what happens to it. An organisation unit with a space is not deleted
  (`409`).

# Who sees and who changes [D]

* **Sees:** whoever may see the team (`OrgTree::can_see`, see
  [organisation](/architecture/organisation.md)): the team, colleagues of
  the same domain, the levels above, explicit releases. An invisible space
  answers `404`. Roles (#9) narrow this, never widen it.
* **Changes:** a manager of the team or above (`OrgTree::can_manage`, the
  interim manager flag of #7) creates the space, renames it, raises its
  class and keeps its sections. Roles (#9) replace the flag.
* **Bundles** call `spaces::require_visible(user, space_id)` before they
  touch anything inside a space, and take `space_id` from the path (the
  registry's start check enforces the path parameter).

# Slots

* Six slots in this order: board, items (the cards of the team's work items), desk (the ticket desk), wiki, files, chat (`ulb_core::space::Slot`).
* A bundle fills a slot with `inventory::submit!(SpaceSlot { slot, bundle,
  path })` in its own file. `path` contains `{space_id}` and lies under the
  bundle's `Views` prefix, so the bundle's switch (instance or space)
  hides the page and the slot together. `space::check_slots` refuses a
  slot claimed twice, an unknown bundle, or a path outside the views; the
  test `every_registered_slot_is_valid` runs it over every claim linked
  into the application (not at boot, to keep `src/app.rs` free of a
  second check line).
* A slot is shown only while a bundle fills it and that bundle is on for
  the instance and the space; until the first bundles exist the space page
  says "Noch keine Bereiche eingeschaltet."

# Interfaces

Registry commands (REST and MCP, same name), signed-in users only:

| Command | REST | Who |
|---|---|---|
| `spaces.index` | `GET /api/spaces` | the spaces the caller sees |
| `spaces.show` | `GET /api/spaces/{space_id}` | `can_see` (else `404`); sections and visible slots |
| `spaces.store` | `POST /api/spaces` | manager of the team |
| `spaces.update` | `PATCH /api/spaces/{space_id}` | manager; name, class raised only |
| `spaces.sections.store` | `POST /api/spaces/{space_id}/sections` | manager |
| `spaces.sections.update` | `PATCH /api/spaces/{space_id}/sections/{section_id}` | manager |
| `spaces.sections.destroy` | `DELETE /api/spaces/{space_id}/sections/{section_id}` | manager |

* Page `GET /spaces/{space_id}` (Inertia `spaces/Show`): name, team,
  class, slots, sections.
* Shared Inertia prop `spaces` (`id`, `name`), sorted by name;
  the shell lists it under "Räume" in the left navigation.
* Console (operator, until #9 brings an operator role):
  `space:create <name> --team <id|name> [--class V1|V2|V3]` and
  `org:join <email> <unit id|name> [--manages]`. `org:join` is the only
  way to make the first manager: the API needs one to change anything.

# Red-team [V]

| # | Risk | Answer |
|---|---|---|
| S1 | Another institute learns that a space exists | `404` on page, REST and MCP; navigation lists only visible spaces (feature and Playwright tests) |
| S2 | A V3 space or V4 content in zone N | `check_class` on create and update; table check admits only V1 to V3 |
| S3 | Lowering a class exposes content | refused (`422`) |
| S4 | A slot stays visible although its bundle is off | slots computed from the switches per request; page path must lie under the bundle's views so the switch also answers `404` there |
| S5 | A section of another space reached through a space the caller manages | sections are looked up with their space (`404`) |
| S6 | Two requests create two spaces for one team | transaction advisory lock plus unique index |
| S7 | Navigation cost under 2,000 users: the shared prop loads the tree and the spaces on every page | a few hundred rows; cache when the load test shows a need |
| S8 | A plain member of a team cannot add its own services | intended until #9: roles decide who keeps sections |
| S9 | `spaces.store` answers `404` for an unknown team and `403` for a foreign one, so unit ids can be probed | no leak: the organisation chart is readable by every signed-in user ([organisation](/architecture/organisation.md)) |
| S10 | Mass creation of sections | one limit per account on every write command over REST and MCP (`WRITE_LIMIT_PER_MINUTE`, #237, `every_write_command_is_limited_per_account_on_both_doors`); only managers can write today |
| S11 | Rows of a V3 space declared V2 (`Classified` is static) | holds while zone N refuses V3 spaces; #16 must declare the rows of zone V3 as V3 |
| S12 | REST and MCP differ in a rights check | `every_spaces_command_refuses_alike_on_both_doors` runs every spaces command through both doors and fails for a new command without a case |
