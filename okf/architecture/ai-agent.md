---
type: Architecture
title: AI agent in the chat
description: Bundle ai-agent (#85, CHT-09, #760) - the configured agent answers in the chat, reads with the asker's rights, proposes writes as cards a person confirms; the shared tool loop; abuse potential.
tags: [architecture, bundle, ai-agent, chat, llm]
status: draft
generated: { by: claude-code/sonnet-5.5, at: 2026-12-19T01:30:00Z }
sources:
  - id: cht-09
    resource: /requirements/cht/CHT-09.md
    title: "CHT-09 KI-Agent im Chat"
  - id: bi-platform
    resource: /architecture/bi-platform.md
    title: "BI platform: chat tool loop, providers per class"
  - id: chat
    resource: /architecture/chat.md
    title: "Chat bundle: spaces, threads, live delivery"
---

# Requirements

The criteria CHT-09.1 to .7 are in [CHT-09](/requirements/cht/CHT-09.md);
its decisions [D] hold here. The agent is a chat author of kind `agent`
([chat]), not an account that can sign in.

# Slices

| Slice | What | State |
|---|---|---|
| 1 | The shared tool loop `ulb_core::agent` and the pure rules `ulb_bundle_ai_agent::rules` | Merged (PR 815): loop, rules, bundle registered with `ai_agent.status` (agent off), empty demo set |
| 2 | Tables, admin configuration (name, provider, model, instructions, allow-list), event log, token limit per person and day | Merged (PR 832), see [Configuration](#configuration-and-limits): settings by the admin, `ai_agent_turns`, tokens per person and day |
| 3 | Tools as registry commands: `GET` runs with the asker's rights, writes become proposals | Merged (PR 847), see [Tools](#tools); the clearance class of results and a cap on tool calls per person and day come with slice 4 (#825) |
| 4 | 4a (#825) answer to an `@` mention (merged, PR 859), 4b (#854) provider (merged, PR 978), 4c (#855) private conversation | 4a and 4b merged, 4c open, see [Answering](/architecture/ai-agent-answering.md) |
| 5 | Proposal cards: confirm, reject, expiry, one-time run | Open, #760 |
| 6 | Hand-over from other bundles (ticket triage, AUT-03, TKT-10) | Open, #760 |

# One tool loop

The loop is a state machine without transport, database or clock
(`ulb_core::agent`): the glue calls the provider, feeds each reply to
`Loop::on_reply` and does what the action says. At most 30 tool steps per
request; a reply that would make it more is refused as a whole. Calls of
tools that were not offered are never run and answered with an error;
rounds that run nothing are capped the same way. The tokens of every reply
count against the person's budget and a loop over budget stops. Tool output
reaches the model only through `tool_output_frame`, which marks it as data
and neutralises every `tool-output` tag inside it. The BI chat ([bi-platform],
#416) uses this loop and no loop of its own.

# Configuration and limits

* **[D]** One settings row (id 1) holds name, on/off, provider key (a
  connection of the data-access bundle, #369; checked only when used),
  model, instructions, the allow-list of command names and the daily token
  limit (default 200,000, 1,000 to 10,000,000). Before the first save the
  agent is off. Switched on, it needs a provider and a model.
* **[D]** Saving and reading the settings need `ai_agent.manage` on the
  root (`PUT` and `GET /api/ai-agent/settings`); the allow-list may name
  only registered commands. `GET /api/ai-agent/status` answers every
  person: on or off, the name only while on, their tokens left today.
* **[D]** `ai_agent_turns` is the agent's append-only log (as
  `bi_chat_turns` of the BI chat): a trigger refuses UPDATE, DELETE and
  TRUNCATE and the runtime role may only insert and select. Slice 2 logs
  every settings change; later slices log turns, tool calls, proposals,
  confirmations and rejections.
* **[D]** Tokens per person and UTC day (`ai_agent_usage`) are charged in
  one statement (`INSERT ... ON CONFLICT DO UPDATE ... WHERE total <=
  limit`), so parallel requests never exceed the limit together; a charge
  over the limit answers `429` and charges nothing.

# Tools

* **[D]** `tools::tools_for(user)` is the admin's allow-list intersected
  with the registered commands the person may run (`registry::may_run`:
  a read-only account gets `GET` commands only), sorted, without
  duplicates; empty while the agent is off. Names that no longer exist are
  skipped. `GET /api/ai-agent/status` shows the caller their tool names.
* **[D]** `tools::call(user, name, arguments)` runs a `GET` command through
  `registry::execute` as the asker, so every right, switch, hidden-object
  `404` and input check is the one of REST and MCP; a refusal comes back as
  `Outcome::Error` with the REST status. Any other command never runs
  here: it is `Outcome::Proposal` with the arguments as sent and does not
  count as a write against the person's limit (slice 5 turns it into a
  card; the confirming person's rights are checked then). A name that is
  not offered is `UnknownTool` and runs nothing; arguments that are no JSON
  object are `422`.
* **[D]** Every call is one row of `ai_agent_turns` (`tool.call`,
  `tool.proposed`, `tool.refused`) with the tool name and the kind of
  outcome, never the arguments' values or the result data.
* **[D]** Data class gating of results and the cap on tool calls come with
  slice 4a, see [Answering](/architecture/ai-agent-answering.md).

# Rules

* Tools are the admin's allow-list intersected with the commands the asking
  person may run (`select_tools`); `GET` runs, every other method becomes a
  proposal (`route`).
* A proposal expires after 24 h and is confirmed or rejected once
  (`Proposal`); the confirming person must hold the right and the command
  runs as them.
* Data goes to the provider only up to the class its connection is cleared
  for, V4 never in full (`disclosure`).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| A1 | Text in a message, ticket or tool result talks the agent into acting | Tool output is framed as data; the agent only proposes, a click of a person runs | `output_cannot_forge_or_close_the_frame_in_any_spelling`, `the_tool_name_cannot_leave_the_attribute`; the click rule itself Open, #760 |
| A2 | The agent writes without a person confirming | Every non-`GET` command is a proposal | `only_get_runs_every_other_method_is_a_proposal`; the cards Open, #760 |
| A3 | A confirmation runs twice or after it expired | Proposal state machine with 24 h expiry; the one-time value under concurrency is Open, #760 | `a_proposal_expires_exactly_after_the_ttl`, `every_state_and_action_has_one_outcome`, `a_finished_proposal_stays_finished_and_is_never_expired` |
| A4 | The agent sees more than the asker may see | Tools run with the asker's rights, intersected with the allow-list | `tools_are_the_sorted_intersection_for_every_combination`; running with the asker's rights Open, #760 |
| A5 | Data above the provider's cleared class leaves the platform | Counts and field names only above the class; V4 never | `disclosure_follows_the_clearance_and_v4_is_never_shown` |
| A6 | A runaway loop or a flood of requests burns tokens | 30 tool steps, idle rounds capped, tokens per person and day | `thirty_steps_in_one_reply_run_the_thirty_first_stops`, `rounds_that_run_nothing_end_after_as_many_as_steps_are_allowed`, `a_budget_equal_to_the_use_is_allowed_one_more_token_stops`; the per-day limit Open, #760 |
| A8 | Someone without the right changes the agent's provider, instructions or tools | Settings need `ai_agent.manage` on the root; the allow-list names only registered commands | `the_settings_need_the_key_on_the_root`, `a_refused_update_changes_nothing` |
| A9 | The log of the agent's actions is changed afterwards | Append-only table, trigger and runtime role; a save and its log entry in one transaction | `events_are_never_changed_or_deleted`, `a_save_and_its_log_entry_stand_or_fall_together`, `the_runtime_role_holds_exactly_its_rights_on_every_table` |
| A10 | Parallel requests overshoot a person's daily tokens | One-statement charge; tokens really used are recorded even over the limit | `parallel_charges_never_exceed_the_limit_in_total`, `parallel_charges_of_more_than_half_let_exactly_one_through`, `tokens_really_used_are_always_recorded_and_then_nothing_is_left` |
| A11 | The agent reads or writes more than the asker may, or runs a command not on the allow-list | Reads go through `registry::execute` as the asker; the tool list is the allow-list intersected with what the person may run; writes never run in the tool; a switched-off bundle's commands are not offered | `a_tool_that_is_not_offered_runs_nothing`, `the_tools_are_the_allow_list_the_person_may_run_sorted_and_once`, `every_command_is_offered_exactly_when_allowed_and_runnable`, `a_read_without_the_right_is_refused_as_rest_refuses_it`, `every_read_runs_or_is_refused_and_every_write_is_never_run`, `a_write_is_a_proposal_and_never_runs_even_for_an_admin`, `a_switched_off_bundle_offers_no_tools` |
| A12 | A tool call leaks data into the log | The log holds the tool name and the outcome kind only; a name the model made up is kept only when it is shaped like a command name; 5xx failures are logged without their message | `every_call_is_logged_by_kind_without_its_values`, `an_unknown_name_the_model_made_up_never_reaches_the_log`, `a_failing_call_is_logged_and_the_error_reaches_the_caller` |
| A7 | A name that looks like the agent's draws requests to the wrong author | Names are checked; only the admin sets it; mention parsing is exact | `a_name_holds_only_letters_digits_underscore_and_dash`, `a_mention_inside_a_word_or_of_a_longer_name_is_not` |
