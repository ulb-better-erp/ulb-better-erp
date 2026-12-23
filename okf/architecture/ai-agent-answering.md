---
type: Architecture
title: AI agent, answering a mention
description: Slice 4 of the agent in the chat (#825, #854, #855) - agent message as chat author, answer job, provider trait, clearance gate, token cost per tool call, abuse potential.
tags: [architecture, ai-agent, chat, llm]
status: draft
generated: { by: claude-code/sonnet-5.5, at: 2026-12-20T00:00:00Z }
sources:
  - id: ai-agent
    resource: /architecture/ai-agent.md
    title: "AI agent bundle: loop, settings, tools"
  - id: chat
    resource: /architecture/chat.md
    title: "Chat bundle: spaces, threads, live delivery"
---

# Answering

This page belongs to [the agent bundle](/architecture/ai-agent.md) (slice 4); the
[chat](/architecture/chat.md) holds the messages.

Slice 4 is built in three parts: 4a is the whole answer flow against a
`Provider` trait, 4b the real provider behind it, 4c the private
conversation. Nothing in 4a needs a network.

* **[D]** An agent message is a `chat_messages` row with `agent = true`,
  `author_id` NULL and `on_behalf_of` the asking person (migration: the
  author column becomes nullable). The agent is no account. Its name is the
  configured name at reading time; the author hiding of the chat (RCH-02)
  never hides an agent message, since the agent is not a person.
* **[D]** `chat.messages.store` stays as it is, plus one step after the
  insert: when the agent is on and `rules::mentions_agent(body, name)`, one
  queued job `ai_agent.answer {message_id}` is dispatched. The request
  returns at once; the answer arrives on the live channel like any message.
  An agent message never starts a job, so the agent cannot answer itself.
* **[D]** The job runs as the person who wrote the mention: they must still
  be an enabled account; the tool list is theirs, narrowed by who reads
  the answer (A20: in a space `tools::tools_in`, alone `tools::tools_for`);
  the context is the last 20 entries of the same timeline or thread as that
  person may read them (all person names hidden, also the asker's), each
  inside `tool_output_frame` data framing, never as instructions: the
  asker's own entries as `asker`, everyone else's as `chat`.
  The chat text and the instructions reach the provider only if its
  connection is cleared for V2, else the turn fails (`Failed`, nothing
  sent). One answer per mention: the job first claims it (`turn.claimed`
  row, unique per message), and the bundle switch is checked again in the
  job. Tool names that were not offered are answered as unknown without
  running anything and logged as one `tool.refused` row per reply. The
  answer is posted in the same place (space chat or the thread of the
  asked message) and published on `spaces.{id}.chat`.
* **[D]** The provider is a trait (`complete(request) -> reply with text,
  tool calls and usage`). 4a has no real implementation: without an
  installed provider the agent posts one short message that it is not
  reachable, and logs `turn.failed`. Tests install theirs through
  `provider::install`.
* **[D]** 4b (#854, merged): with nothing installed, the provider named in
  the agent settings is one of the BI platform's central OpenAI-compatible
  providers (`bi_platform::llm`, BI-11); the agent builds no second client.
  Key file, zone refusal, the provider's own daily and monthly budgets and
  the clearance of the connection `llm-<name>` stay in that module; the
  agent's own day budget counts on top. A tool output is sent as the answer
  to the next unanswered call of the last assistant turn, in call order. A
  provider that is not configured is "not reachable"; any provider error is
  the plain failure message and its text never reaches the chat (tests in
  `tests/ai_agent_llm.rs`).
* **[D]** The provider call goes through `ulb_core::agent::Loop`: 30 tool
  steps, idle rounds capped, token budget of the person's day. Before each
  provider call `usage::left` is checked (none left: the agent answers that
  the day's budget is used up and the provider is never called) and the
  tokens really used are recorded afterwards (`usage::record`). Every
  offered tool call also costs a fixed 500 tokens of that budget, so the
  daily budget is the cap on tool calls per person and day. Parallel
  mentions can overshoot the agent's day by about one reply each (the
  provider's own budgets of the BI platform reserve before sending and do
  not overshoot).
* **[D]** Results reach the model only through the clearance gate: the
  class of a `GET` result is the class of its service (`service_of` and
  `data_class`, V2 when the command names no service, V4 when the class
  cannot be read), as the MCP door does. If the provider's connection
  (`llm-<provider>`) is not cleared for that class, or the class is V4, the
  model gets counts and field names only (`rules::disclosure`). The
  proposal of a writing command is answered to the model as "proposed,
  waits for a person"; the card itself is slice 5.
* **[D]** A provider error, a refused call or an exhausted loop gives one
  plain German message by the agent and one `turn.failed` row; there is no
  automatic retry.

# Private conversation (slice 4c, #855)

* **[D]** Each person has one private conversation, own rows in the table
  `ai_agent_messages` (`user_id`, `from_agent`, `body` 1 to 4,000
  characters, `created_at`; class V2, `Classified`). Only that person reads
  or writes it: the commands take the person from the call, never from the
  input, so there is no way to name someone else's conversation.
* **[D]** Commands (instance-wide, the bundle switch of the instance
  counts): `ai_agent.conversation.show` (`GET`, newest 50, `before` pages
  back), `ai_agent.conversation.send` (stores the message, queues the
  answer job `ai_agent.answer_private {message_id}`, returns at once) and
  `ai_agent.conversation.clear` (deletes the person's own rows). A person
  may store at most 200 messages a day (`429`), so a flood of messages is
  cut where it starts, not only by the token budget.
* **[D]** The job is the answer flow of this page: the same checks (agent
  on, asker enabled, bundle switch), the same tools, clearance gate and
  budget; one answer per message through the claim row (kind
  `turn.claimed_private`, unique per message id). Only the context
  differs: the last 20 rows of this person's conversation (agent rows as
  assistant turns, the rest framed as data), nothing of any space.
* **[D]** The answer is stored as a `from_agent` row and published on the
  private channel `users.{id}.agent` as `agent.message`, whose check lets
  in only that user. Without a live server the panel reloads, as the chat.
* **[D]** The surfaces (the chat column and the chat app, CHT-11) come
  with 4c-ui after the commands; the commands are complete on their own.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| A13 | A request talks the agent into more than the asker may do, via text in the chat | Context is framed as data; the job runs as the asker with `tools_for`; writes stay proposals | Test: `tests/ai_agent_answer.rs`, `text_in_the_chat_cannot_change_the_instructions_or_the_tools`, `a_write_is_answered_as_proposed_and_never_runs`, `a_tool_that_is_not_offered_is_answered_as_an_error_and_runs_nothing`, `no_person_name_goes_to_the_provider_so_the_answer_cannot_reveal_one` |
| A14 | Data above the provider's clearance leaves the platform in a tool result | Results pass the class gate; counts only above the clearance, V4 never | Test: `tests/ai_agent_answer.rs`, `a_result_above_the_providers_clearance_reaches_it_as_field_names_only`, `a_provider_not_cleared_for_the_chat_gets_nothing_and_the_turn_fails`, `a_list_summary_leaves_out_keys_that_are_not_field_names` |
| A15 | The agent answers itself or another agent message in a loop | An agent message never starts a job; one job per mention | Test: `tests/ai_agent_answer.rs`, `the_agent_never_answers_itself`, `parallel_runs_for_one_mention_post_exactly_one_answer`, `a_mention_is_answered_once_however_often_the_job_runs` |
| A16 | A flood of mentions or tool calls burns tokens | Budget checked before each provider call, 500 per tool call, the agent says so at the limit | Test: `tests/ai_agent_answer.rs`, `the_tokens_really_used_and_500_per_tool_call_are_charged_to_the_asker`, `with_the_days_tokens_used_up_the_agent_says_so_and_never_calls_the_provider`, `a_provider_that_always_asks_for_tools_stops_after_thirty_steps` |
| A17 | A person reads or writes the conversation of another | The commands take the person from the call; the channel check lets in only the owner | Test: `tests/ai_agent_private.rs`, `nobody_reads_writes_or_clears_the_conversation_of_another_a17`, `only_the_owner_passes_the_channel_check_a17` |
| A18 | Text of the private conversation reaches a space chat or another person's context | The context holds only the asker's own rows; the answer goes to the same conversation | Test: `tests/ai_agent_private.rs`, `the_context_holds_only_the_askers_own_conversation_a18`, `the_context_is_the_last_twenty_rows_up_to_the_message` |
| A19 | A flood of private messages fills the table and burns tokens | 200 stored messages per person and day (`429`), 4,000 characters each, the token budget as before | Test: `tests/ai_agent_private.rs`, `at_most_two_hundred_messages_a_day_and_the_agents_do_not_count_a19`, `an_empty_or_too_long_text_is_refused_and_stores_nothing_a19` |
| A20 | In a space the agent acts with the asker's rights, but everyone there reads the answer: text of another person steers it to read what only the asker may read (#994) | The audience decides (`ulb_bundle_ai_agent::audience`): only the asker's entries are framed as the question and a fixed platform text precedes the instructions; tools only while no entry of the context is anyone else's (the agent's answer to another person counts as theirs), then only commands that address a space, called for the space of the chat, and for one round of results; a result in full only up to the class of a chat message. The private conversation keeps every tool. Decided without the owner [V]. What a call may read for a model and for the readers of a space is A21 | Test: `tests/ai_agent_answer.rs`, `beside_other_peoples_text_no_command_at_all_is_offered_or_runs`, `the_agents_answer_to_another_person_counts_as_that_persons_text`, `only_the_askers_own_entries_are_framed_as_the_question`, `in_a_space_only_commands_that_address_a_space_are_offered`, `a_call_that_addresses_another_space_neither_runs_nor_is_proposed`, `a_read_that_takes_its_space_from_the_path_runs_only_for_the_space_of_the_chat`, `after_one_round_of_results_a_turn_in_a_space_gets_no_further_tool`, `another_persons_entry_counts_exactly_while_it_is_among_the_last_twenty`, `another_person_cannot_forge_the_frame_of_the_asker`; `tests/ai_agent_private.rs`, `alone_with_the_agent_every_tool_is_offered_and_the_text_is_the_question` |
| A21 | The agent reads for its asker what a model or the other readers of a space must not get: an object flagged as possibly V4 (a reviewer reads it), persons only the asker sees, a read that answers by its caller, an earlier answer that repeats other people's text (#1073) | Every tool call runs as for a model (`v4_flags::through_model`: nobody reviews), the agent answers in no flagged space or thread (`answer::readable_for_a_model`) and the chat's reads keep a flagged thread from a model (`chat::kept_from_model`). In a space a call also runs without person sight (`org::without_persons`, the caller's own name included) and behind the V2 door, only reads declared `SameForReaders` next to the command are offered (so far `chat.timeline`, `chat.members`), a refusal of a space finder reads like an object elsewhere, and the agent's earlier answers stay out of the context while the turn gets tools. Decided without the owner [V]: allow by declaration; a follow-up in a space does not see the previous answer. Open: AI clients over MCP for a reviewer (#1000); the V2 door around the place check shows only in zone V3 | Test: `tests/v4_flags.rs`, `the_agent_never_reads_a_flagged_artifact_even_for_the_reviewer`, `the_agent_answers_in_no_flagged_place_even_for_the_reviewer`; `tests/ai_agent_answer.rs`, `every_read_declared_alike_answers_two_readers_of_a_space_alike`, `every_read_declared_alike_for_readers_is_a_read_of_a_space`, `a_read_that_answers_by_its_caller_does_not_run_in_a_space`, `a_call_in_a_space_runs_as_for_all_its_readers_and_alone_as_for_the_asker`, `in_a_space_a_read_names_no_person_even_to_an_asker_who_sees_them`, `for_readers_beside_the_caller_nobody_sees_a_person`, `person_sight_is_decided_in_one_file`, `while_a_space_gets_tools_no_earlier_answer_of_the_agent_is_in_the_context`, `an_object_the_asker_may_not_see_reads_like_one_elsewhere_and_runs_nothing` |
