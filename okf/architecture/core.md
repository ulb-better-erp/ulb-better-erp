---
type: Architecture
title: Bundle core - acceptance and abuse potential
description: The closing page of bundle core (issue 5) - how each acceptance criterion is met and tested, and the abuse potential of the core with the test for every risk.
tags: [architecture, bundles, core, security, acceptance]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T22:30:00Z }
---

# Scope

The core is the always-on part of the platform: identity, organisation,
roles, spaces, references, event log, registry, outbox, shell and the two
zones ([bundles](/architecture/bundles.md), table "Core"). Its slices are
the sub-issues of #5: #6 to #16, #119, #148, #149, #175 and #176, all
closed. Each part has its own page with its design and red-team; this page
closes the bundle as a whole.

# Acceptance criteria of #5

| Criterion | How it holds | Test |
|---|---|---|
| All sub-issues closed | `cargo xtask queue` lists #5 as a closing package only when every child is closed | `crates/xtask/src/queue/packages.rs` |
| The switch blocks at least one action and one view | **[E]** the core is always on and has no switch ([bundles](/architecture/bundles.md)). The criterion holds the other way round: a stored row that switches `core` off for the instance and for a space blocks no core command, tool or view; `bundle:switch core off` is refused. The switch of every feature bundle is tested generically | `the_core_cannot_be_switched_off`, `the_core_is_always_on`, `the_console_switches_bundles`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| Every command is reachable through REST and MCP | Every command of the core is registered once and served on both doors; every `/api/` route is a command | `every_api_route_is_a_command_and_every_command_a_route`, `mcp_lists_every_command_while_all_bundles_are_on`, `every_get_command_answers_alike_on_both_doors` |
| Completed "Abuse potential" section | The section below; `cargo xtask abuse-tests` (CI job "Fragments and OKF log") fails on the placeholder "To be completed" and on a named test that does not exist | `crates/xtask/src/abuse_tests.rs` |

# Abuse potential [D]

Rights checks run on the server, in the command, once for both doors
([registry](/architecture/registry.md)). The red-team tables of the part
pages go deeper; this table names the risks that cross parts.

| # | Risk | Answer | Test |
|---|---|---|---|
| C1 | Rights bypass through REST or MCP: one door checks less | One command, rights in `run`; tests call both doors and compare | `rest_and_mcp_answer_alike`, `rest_and_mcp_apply_the_same_checks`, `every_spaces_command_refuses_alike_on_both_doors`, `link_commands_refuse_alike_on_both_doors` |
| C2 | A route outside the registry that MCP and the switches do not see | Parity test over the route table | `every_api_route_is_a_command_and_every_command_a_route` |
| C3 | Switching the core off to lock everyone out | The core has no switch; stored rows are ignored | `the_core_cannot_be_switched_off`, `the_core_is_always_on` |
| C4 | Confidentiality-class leak: a model or badge without a class, a V3 or V4 object in zone N | Every model is `Classified` (CI `check-classes`); resolvers cannot widen their class; zone N refuses V3 and V4 spaces | `crates/xtask/src/classes.rs`, `a_resolver_cannot_widen_the_class_of_its_type`, `zone_n_refuses_v3_and_v4_spaces` |
| C5 | Probing ids: hidden objects answer differently from missing ones | Visibility first, the same `404` | `a_hidden_id_answers_exactly_like_a_missing_one`, `member_commands_do_not_reveal_whether_an_account_exists`, `a_hidden_artifact_keeps_its_history_hidden` |
| C6 | Rights escalation through roles | Nobody gives more than they hold | `nobody_assigns_more_than_they_hold`, `the_last_administrator_stays` |
| C7 | Password and second-factor guessing, also behind a forged proxy header | Throttles per address and client; only the trusted proxy's header counts | `five_failures_a_minute_lock_the_address_on_this_client`, `a_forged_header_from_a_client_does_not_escape_the_limit`, `guessing_is_limited_to_five_codes_a_minute` |
| C8 | Forged or deleted history | The database refuses update, delete and truncate; no write door | `the_database_refuses_to_update_an_event`, `the_database_refuses_to_delete_an_event`, `nobody_can_write_events_through_rest` |
| C9 | Personal data kept in the history against GDPR | Redaction replaces values and keeps the event | `a_redaction_replaces_the_values_and_keeps_the_history` |
| C10 | Mass reads through badges | At most fifty ids per request | `one_request_resolves_at_most_fifty_ids` |
| C11 | Mass actions: a caller runs write commands in a loop | One limit per account on every write command, both doors, before hook and `run`: `429` with `Retry-After` (`WRITE_LIMIT_PER_MINUTE`, default 60, #237) | `every_write_command_is_limited_per_account_on_both_doors`, `a_write_over_the_limit_runs_nothing` |
| C12 | A side effect sent twice (mail, GitLab write) | Dedupe key in the outbox | `the_same_key_is_stored_once` |
| C13 | Insecure production start: session cookie without Secure, local accounts | The start stops | `an_explicitly_insecure_cookie_stops_the_production_start`, `local_accounts_in_production_stop_the_start` |
| C14 | V3 secrets or networks in zone N | The start of zone N stops | `a_v3_credential_in_zone_n_stops_the_start`, `zone_v3_holds_no_setting_of_zone_n` |
| C15 | A possibly V4 artifact stays visible | The flag hides it for everyone but the reviewer | `a_flag_hides_the_artifact_for_everyone_but_the_reviewer` |
| C16 | A view addressed by object id passes the switch of its space | Views declare how each parameter finds its space, as commands (#205, #216) | `a_space_switch_blocks_views_of_objects_of_that_space`, `every_view_parameter_of_a_bundle_declares_its_space` |
| C17 | Any account hides an organisation unit, its subtree and their spaces by flagging it as possibly V4 (#992) | A unit is flagged only by who may manage it, from inside or above; everyone else gets the answer of an unknown reference, and the page offers the button only to who may flag. Other artifacts stay flaggable by whoever sees them | `a_flagged_unit_leaves_the_chart_and_the_root_cannot_be_flagged`, `a_flagged_artifact_is_hidden_at_every_door_of_its_type` |
