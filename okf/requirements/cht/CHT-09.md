---
type: Requirement
title: "CHT-09 KI-Agent im Chat"
description: "Requirement CHT-09 (ai-agent) from a conversation of 2026-12-18: work with the configured agent in the chat, give it requests, it proposes actions."
tags: [requirements, cht, chat, ai-agent, llm]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T09:45:00Z }
x-ulb-issue: 760
x-ulb-origin: conversation
x-ulb-system: ai-agent
x-ulb-aspects: 5d77dccb3a58d623
sources:
  - id: owner
    resource: project thread "Add chat agent and desktop chat client", 2026-12-18 09:34 UTC
    title: "ich möchte es auch gerne haben, dass man wie bei claude tag im slack, dass ich im chat mit dem konfgurierten agent aufgaben erledigen kann bzw. der da anfragen gestellt bekommen kann und aktionen vorschlagen kann."
  - id: aut-03
    resource: /requirements/aut/AUT-03.md
    title: "AUT-03 KI-Agent mit Bestätigung"
  - id: bi-platform
    resource: /architecture/bi-platform.md
    title: "BI platform: chat tool loop, providers per class, no write tool"
  - id: chat
    resource: /architecture/chat.md
    title: "Chat bundle: spaces, threads, live delivery"
---

# CHT-09 KI-Agent im Chat

The owner's text, word for word ([owner]):

> ich möchte es auch gerne haben, dass man wie bei claude tag im slack,
> dass ich im chat mit dem konfgurierten agent aufgaben erledigen kann
> bzw. der da anfragen gestellt bekommen kann und aktionen vorschlagen
> kann.

Origin: a conversation with the owner. The owner put it into release 1
with focus ([acceptance](/requirements/acceptance-chat-agent.md)), so the
issue carries `prio:hoch` and no `gespräch`. It widens [AUT-03][aut-03] (agent with
confirmation, for tickets) to the whole chat.

## Criteria

- **CHT-09.1** In a space chat or a thread, a message that mentions the
  agent (`@` plus its configured name, CHT-05) is a request; the agent
  answers in the same place, visible to everyone who reads it
- **CHT-09.2** Each person has a private conversation with the agent
  (only that person reads it), reachable from the chat column and the
  chat app (CHT-11)
- **CHT-09.3** The agent reads only through tools that are bundle
  commands, run with the rights of the person who asked; it never sees
  what that person may not see
- **CHT-09.4** The agent never writes by itself: a writing command is a
  proposal card (command, values, what it changes) in the chat; it runs
  only when a person who may run that command confirms it, under that
  person's identity; it can be rejected, and it expires
- **CHT-09.5** The admin configures the agent centrally: name, provider
  and model (BI-11), instructions, and the allow-list of commands it may
  use as tools; switched off, it does not answer and the `@` entry is
  gone
- **CHT-09.6** Other parts of the platform can hand the agent a request
  in an artifact's thread (first user: ticket triage, AUT-03 and TKT-10);
  its answer and proposals land in that thread
- **CHT-09.7** Every turn, tool call, proposal, confirmation and
  rejection goes to the event log; tokens per person and day are limited

## Decisions

* **[D]** One tool loop for the platform: the agent and the BI chat
  ([bi-platform]) use the same loop (provider call, tool steps, at most
  30 per request, budgets, audit). The build moves it from the BI bundle
  into a shared place instead of writing a second one.
* **[D]** Tools are registry commands; the tool list is the intersection
  of the admin's allow-list and the commands the asking person may run.
  `GET` commands run as tools directly; every other command only becomes
  a proposal (CHT-09.4). The same check sits in `registry::execute`, so
  REST, MCP and the agent cannot drift apart (parity test).
* **[D]** On behalf of, never more (as BI-16): a confirmation runs the
  command as the confirming person, who must hold the right; the agent
  account itself holds no permission.
* **[D]** Classes: data goes to the provider only up to the class the
  provider's connection is cleared for (#369, DAC-S3); above it the tool
  answers with counts and field names only, as `bi.query` does.
* **[D]** Text from tools, messages and artifacts is data for the model,
  never instruction to the platform: a proposal shows exactly what will
  run, and only the click runs it (prompt injection can at worst propose).
* **[D]** The agent is a chat author of kind `agent`, not a user account
  that can sign in. Its answers stream on the same live channel as
  messages (`spaces.{id}.chat`, private conversation on a per-person
  channel); without a live server the client reloads, as the chat does.
* **[D]** A proposal expires after 24 h and runs at most once (one-time
  value under concurrent confirmations, `crate::limits` race-test
  pattern).
* **[U]** Zone V3 spaces: no agent until a provider is cleared for V3.
