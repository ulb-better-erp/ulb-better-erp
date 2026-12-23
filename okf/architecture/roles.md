---
type: Architecture
title: Roles and permissions
description: Roles defined at run time, assigned per organisation unit; permission keys declared in code; escalation rules, RCH-02 and the commands of core slice #9.
tags: [architecture, core, roles, permissions, security]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T20:45:00Z }
sources:
  - id: issue-9
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/9
    title: "core: Roles defined at run time, scoped to organisation units"
  - id: requirements
    resource: /requirements/source-2026-12-08.md
    title: "Anforderungen Stakeholder-Plattform, 2026-12-08: ANF-04, RCH-01, RCH-02, KAP-07, KPI-04, KPI-05, AUT-09, KAD-07, FLV-11"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| RCH-01, ANF-04 | The department head sets up roles and assigns people; approvals follow roles | `core.roles.*` commands, `ulb_core::org::roles` |
| RCH-02 | The division (Dezernat) sees no teams, persons or utilisation | permission `org.people.view`, members and assignment lists, classification test of every read command |
| AUT-09, KAD-07, FLV-11 | Release of tools, moderation, boards are roles the organisation gives to several people | the same roles; the bundles declare their own keys |

# Model [D]

Decided by Claude under the owner's delegation; overridable.

* **Permission** = a key declared in code where it is checked
  (`inventory::submit! { PermissionEntry { key, root_only, description } }`,
  no shared list), named `<area>.<thing>.<verb>`. A bundle brings its own
  keys. `core.permissions.index` lists them.
* **Role** = a row: name, owner unit, set of keys. Created, renamed,
  changed and deleted at run time. A role is usable only in the subtree of
  its owner, so an institute defines roles of its own that never take
  effect elsewhere. Names are unique per owner and trimmed by the command
  (REST and MCP alike).
* **Assignment** = user + role + scope unit. The keys hold for the scope
  and everything below it.
* **Roles narrow visibility, they never widen it** (organisation rule
  Q12). A key holds on a target only when the user can see the target
  (`OrgTree::can_see`) and can see the assignment's scope. A person leaving
  their last unit loses every right without touching the assignments.

# Escalation rules [D]

1. Nobody hands out what they do not hold: defining, changing (keys
   before *and* after), deleting, assigning and revoking a role need every
   key of the role at the place where it takes effect.
2. A role is usable only below its owner.
3. Keys marked `root_only` (new organisation levels, switches) only on
   roles of the root.
4. At least one administrator stays: someone holding `core.roles.manage`
   and `core.roles.assign` at the root. A revoke, role change or member
   removal that would remove the last one is rolled back (`409`). On a
   fresh installation the console makes the first one:
   `roles:bootstrap <email>` (role "Administration" with every declared
   key, idempotent, adds keys declared later).
5. A person gets a role only for a unit they reach as a member: it lies
   below one of their units or in the same domain (`ulb_core::org::roles::reaches`,
   else `422`). A release lets another institute read, never manage; a
   grant for a unit the holder only sees through a release does not apply.
   An unknown account answers the same `422`, so ids cannot be enumerated.
6. Revoking needs the same rights as assigning, so a lower unit cannot
   strip a role that a higher one gave. Whoever gets the same keys for the
   same scope is a peer and can revoke the giver; delegate only what you
   would hand over.
7. Every change runs under the organisation write lock (one advisory
   lock), so two concurrent revokes cannot remove the last administrator
   together.

# RCH-02: what "sees no teams" means [D]

* The organisation chart (unit names, levels) stays readable for everyone
  signed in (V2, organisation slice #7). "Teams" in RCH-02 means team
  *details*: who is in a team, their roles, their utilisation and figures
  per team (KAP-07, KPI-04, KPI-05).
* Persons of a unit are visible to its own members, to units it was
  released to, and to holders of `org.people.view` for that unit; a member
  of a higher unit (division, directorate) or a sibling team without that
  key sees none (`404`). This replaces the subtree and domain rule for
  members of #7.
* Assignments are listed to the holder and to whoever holds both
  `core.roles.assign` and `org.people.view` for the unit (the right to
  assign alone does not show persons of the teams below).
* Every read command is classified in `tests/roles.rs`: `PERSON_VIEWS`
  (each runs `the_division_sees_no_persons_of_the_teams_below` over REST
  and MCP, and names the account IDs its answer shows), or it shows no
  persons: then it declares `registry::ShowsNoPersons { command, reason }`
  with `inventory::submit!` next to itself (#281), so a new command edits
  no shared list; the older `WITHOUT_PERSONS` list is closed and shrinks.
  A declaration must name a read command, give a reason and not repeat a
  `WITHOUT_PERSONS` line. A new read command fails
  `every_read_command_is_classified_for_persons` until it is listed, so
  capacity and report views cannot skip the RCH-02 test.
* The rule is one function: `Actor::sees_persons_of(tree, unit)` in
  `ulb_core::org::roles` (pure, mutation-tested), and for a single person
  `Actor::sees_person(tree, person_units)`: visible through any of the
  person's units. The application asks `app::org::persons_seen_by(viewer,
  ids)` for views that name persons beside other data.

## Actors in the history (#163) [D]

Decided by Claude under owner delegation, 2026-12-09.

* `events.history` names an account as actor only to viewers who may see
  that person (`persons_seen_by`): the viewer themself, members of one of
  the person's units, units it is released to, holders of
  `org.people.view` there. Everyone else gets `{"kind": "hidden"}`: the
  event, its time and its values stay, the person does not. Seeing an
  artifact (e.g. the chart, or later a released board) is not seeing who
  works on it. Rejected: an owner exemption for attribution (would leak
  the team's persons to the division as soon as bundles write events);
  "a member of <unit>" (which unit for a person in several, and it still
  tells the division a team's activity per person class).
* No pseudonym per hidden person: a stable stand-in would let the viewer
  count and follow one person across artifacts.
* A person without any unit is visible only to holders of
  `org.people.view` at the root.
* `system` stays named. Person fields in `before`/`after`: below (#208).
* Tests: `the_history_names_actors_only_to_who_sees_them`,
  `a_release_names_the_actors_to_the_receiving_unit` and the
  `events.history` entry of `PERSON_VIEWS`.

## External actors in the history (#207) [D]

Decided by Claude under owner delegation, 2026-12-09. A GitLab name often
identifies a team member, so an external name is a person too.

* **Linked**: a bundle that syncs an external system calls
  `app::events::log::identities::link(source, name, account)` when it knows
  the account of a person of that system (table `external_identities`,
  unique per source and name; a new link replaces the old). The history
  then shows that person's events, also the ones stored before the link,
  as the account's, under the account rule above. The GitLab sync bundle
  must link every GitLab user it can map to an account.
* **Unlinked**: the name is shown only to viewers who see the persons of
  the artifact's **owning unit**. A type whose artifacts belong to a unit
  registers `owners::OwnedType { prefix, owner }` in its own file (like
  `scopes::ScopedType`); `ORG-<id>` is owned by unit `<id>`. Without an
  owning unit the name is a person without a unit: shown only to holders
  of `org.people.view` at the root. Everyone else gets `hidden`.
* Rejected: showing unlinked names to everyone who sees the artifact (the
  division would learn who works on a team's artifact as soon as GitLab
  events arrive); hiding every unlinked name from the team itself (the
  team sees the names in GitLab anyway).
* Rules: `ulb_core::events::check_link` (external source key, clean name),
  `app::org::sees_persons_in`.
* Tests: `the_division_sees_no_external_name_of_a_team_member`,
  `a_link_decides_by_the_linked_account`,
  `an_external_name_without_an_owning_unit_is_named_only_at_the_root`,
  `a_link_needs_an_external_source_and_a_clean_name` (`tests/roles.rs`),
  `every_owned_type_names_one_registered_artifact_type` (`tests/events.rs`),
  `a_link_needs_an_external_source_and_a_clean_name` (core).

## Person fields in the history (#208) [D]

Decided by Claude under owner delegation, 2026-12-11 (the issue proposed
a list of top-level field names on the registered type).

* A type whose state names persons registers
  `app::events::log::persons::PersonFields { prefix, fields, not_persons }`
  in its own file (like `owners::OwnedType`). `fields` are top-level fields
  of `before`/`after` that hold an account ID, an external name, `null`
  or a list of those.
* `events.history` replaces every person in those fields that the viewer
  may not see by the string `"hidden"`, under the actor rules above: an
  account by `persons_seen_by`, an external name linked to an account as
  that account, an unlinked name only for viewers of the owning unit's
  persons. In a list each element is decided alone; `fields` still names
  the field, so the division sees that the assignee changed, not who.
  A redacted value (`[gelöscht]`) and `null` stay.
* So that a bundle cannot forget the declaration, `append` refuses an
  event with a top-level field whose name says it holds a person
  (`persons::looks_like_person`: `assignee`, `reviewer_ids`, `created_by`,
  `assignedTo`, ...) that the type does not declare, either as a person
  field or in `not_persons` (such as `owner_unit`), and a person field
  that holds anything else (an object, a boolean, a negative or
  fractional number, a nested list). Rejected: declaring nothing and
  scanning values for account IDs (an ID is just a number).
* Tests: `the_division_sees_the_change_but_not_the_assignee`,
  `an_external_name_in_a_person_field_follows_the_actor_rules`,
  `an_undeclared_person_or_a_malformed_person_field_is_not_stored`,
  `every_person_fields_declaration_is_sound` (`tests/events_persons.rs`);
  for the whole class, whatever shape the value has,
  `a_viewer_who_sees_nobody_learns_nobody_from_any_value`
  (`src/events/log/persons_tests.rs`).

# Commands

| Name | REST | Who |
|---|---|---|
| `core.permissions.index` | `GET /api/permissions` | every signed-in account |
| `core.roles.index` | `GET /api/roles` | roles of units the caller can see |
| `core.roles.store` | `POST /api/roles` | `core.roles.manage` on the owner + every key |
| `core.roles.update` | `PATCH /api/roles/{role}` | as store, keys before and after; rule 4 |
| `core.roles.destroy` | `DELETE /api/roles/{role}` | as store; `409` while assigned |
| `core.roles.assignments.index` | `GET /api/role-assignments` | own, and where the caller assigns and sees persons |
| `core.roles.assign` | `POST /api/role-assignments` | `core.roles.assign` on the scope + every key; rule 5 |
| `core.roles.revoke` | `DELETE /api/role-assignments/{assignment}` | as assign; rule 4 |

Invisible units, roles and assignments answer `404`, missing keys `403`.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| R1 | Head gives themselves or others more than they hold | rule 1 | `nobody_assigns_more_than_they_hold`, `nobody_creates_a_role_with_keys_they_do_not_hold`, `nobody_widens_a_role_they_only_partly_hold` |
| R2 | Institute reaches the centre or another institute | visibility first (`404`), rule 2 | `an_institute_cannot_reach_another_institute_or_the_centre`, `a_role_of_an_institute_is_unusable_elsewhere` |
| R3 | Rights for a person from elsewhere | rule 5 | `a_person_from_another_institute_cannot_be_given_a_role_here` |
| R4 | Lockout | rule 4, lock | `the_last_administrator_stays` |
| R5 | Lower unit strips a higher one's grant | rule 6 | `a_lower_unit_cannot_strip_a_role_a_higher_one_gave` |
| R6 | Level above reads persons through assignments | RCH-02 list rule | `assignments_are_shown_only_to_the_holder_and_to_who_assigns_there` |
| R7 | REST and MCP differ | one command, every test runs both doors | all of `tests/roles.rs` |
| R8 | Stale grant after leaving a unit | rights need visibility | `roles_never_widen_visibility` (core) |
| R9 | Last administrator removed from the root unit | member removal under rule 4 | `removing_the_last_administrator_from_the_root_is_refused` |
| R10 | Isolated sub-unit hides data from peers | own key `org.units.isolate` | `an_isolated_sub_unit_needs_its_own_key` |
| R11 | Division gives itself sight of persons | rule 1 | `the_division_cannot_give_itself_sight_of_persons` |
| R12 | History repeats an assignee the artifact's view hides | person fields (#208) | `the_division_sees_the_change_but_not_the_assignee`, `an_undeclared_person_or_a_malformed_person_field_is_not_stored` |
| R13 | A role gains power through a table of a bundle (a rule names the role as approver) and a unit lead hands it to themselves (#993) | A table that names a role declares where that power is anchored (`roles::PowerByRole`); giving or taking the role needs `core.roles.assign` at every anchor in the scope, at the root for a power that holds everywhere. Whoever stores a rule for a role already given decides for its holders [V] | `every_table_that_names_a_role_declares_its_power`, `the_role_of_a_rule_of_every_space_is_given_and_taken_from_the_root`, `the_role_of_a_rule_of_a_space_is_given_by_that_team`, `the_role_of_a_rule_in_an_institute_is_not_given_from_beside_it` |

* Deleting an account that holds a role is refused by the database
  (`restrict`), so rule 4 cannot be bypassed that way; accounts are
  disabled instead (#8).
* The administrator holds every key and can give any of them, including
  `org.people.view` for a team. RCH-02 holds for the division because its
  roles do not contain the key and rule 1 stops it from giving the key to
  itself; who holds the administrator role is the organisation's choice.
* Review (mattpocock code-review, 2026-12-08): findings and answers in the
  pull request of #9.
