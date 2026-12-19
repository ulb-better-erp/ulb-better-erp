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
| 1 | The shared tool loop `ulb_core::agent` and the pure rules `ulb_bundle_ai_agent::rules` | Built, next pull request |
| 2 | Tables, admin configuration (name, provider, model, instructions, allow-list), event log, token limit per person and day | Open, #760 |
| 3 | Tools as registry commands: `GET` runs with the asker's rights, writes become proposals | Open, #760 |
| 4 | `@` mention in a space chat or thread, private conversation, answer on the live channel | Open, #760 |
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
| A1 | Text in a message, ticket or tool result talks the agent into acting | Tool output is framed as data; the agent only proposes, a click of a person runs | Open, #760 |
| A2 | The agent writes without a person confirming | Every non-`GET` command is a proposal | Open, #760 |
| A3 | A confirmation runs twice or after it expired | One-time value and 24 h expiry | Open, #760 |
| A4 | The agent sees more than the asker may see | Tools run with the asker's rights, intersected with the allow-list | Open, #760 |
| A5 | Data above the provider's cleared class leaves the platform | Counts and field names only above the class; V4 never | Open, #760 |
| A6 | A runaway loop or a flood of requests burns tokens | 30 tool steps, idle rounds capped, tokens per person and day | Open, #760 |
| A7 | A name that looks like the agent's draws requests to the wrong author | Names are checked; only the admin sets it; mention parsing is exact | Open, #760 |
