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
  be an enabled account; the tool list is `tools::tools_for` for them; the
  context is the last 20 entries of the same timeline or thread as that
  person may read them (names hidden as `hide_authors` hides them), each
  inside `tool_output_frame`-style data framing, never as instructions.
  The answer is posted in the same place (space chat or the thread of the
  asked message) and published on `spaces.{id}.chat`.
* **[D]** The provider is a trait (`complete(request) -> reply with text,
  tool calls and usage`). 4a has no real implementation: without an
  installed provider the agent posts one short message that it is not
  reachable, and logs `turn.failed`. Tests and 4b install theirs through
  `provider::install`.
* **[D]** The provider call goes through `ulb_core::agent::Loop`: 30 tool
  steps, idle rounds capped, token budget of the person's day. Before each
  provider call the person's tokens are charged (`usage::charge`, `429`
  when none are left: the agent answers that the day's budget is used up)
  and the tokens really used are recorded afterwards (`usage::record`).
  Every tool call also costs a fixed 500 tokens of that budget, so the
  daily budget is the cap on tool calls per person and day.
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

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| A13 | A request talks the agent into more than the asker may do, via text in the chat | Context is framed as data; the job runs as the asker with `tools_for`; writes stay proposals | Open, #825 |
| A14 | Data above the provider's clearance leaves the platform in a tool result | Results pass the class gate; counts only above the clearance, V4 never | Open, #825 |
| A15 | The agent answers itself or another agent message in a loop | An agent message never starts a job; one job per mention | Open, #825 |
| A16 | A flood of mentions or tool calls burns tokens | Tokens charged before each provider call, 500 per tool call, `429` at the limit | Open, #825 |
