---
type: Requirements Acceptance
title: Acceptance criteria of the chat agent and the chat app
description: Release scope of CHT-09 (agent in the chat) and CHT-11 (chat as installable PWA); in release 1 by the owner's decision of 2026-12-18.
tags: [requirements, release, acceptance, chat, ai-agent, pwa]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-18T09:50:00Z }
sources:
  - id: owner
    resource: project chat, 2026-12-18 09:36 UTC
    title: "setze einen fokus auf die BI plattform funktionalität und den chat. das sollte jetzt aufgesetzt werden und auf jedenfall im release 1 da sein."
  - id: owner-api
    resource: project chat, 2026-12-18 09:35 UTC
    title: "ja API offen halten als anforderungen, aber muss nicht implementiert werden."
---

# Scope **[E]**

The owner decided on 2026-12-18 ([owner]) that the chat, with the agent
in it, belongs to release 1 and has focus now. So
[CHT-09](/requirements/cht/CHT-09.md) and
[CHT-11](/requirements/cht/CHT-11.md) join the scope of the
[main page](/requirements/acceptance.md); their issues carry `prio:hoch`
and no `gespräch`. [CHT-10](/requirements/cht/CHT-10.md), the open API
for native clients, stays a requirement without a build ([owner-api]) and
has only a `later` row here.

# Rows

| Criterion | What is checked | Release 1 |
|---|---|---|
| CHT-09.1 | An `@` mention of the agent in a space chat or thread is answered there | gap #760 |
| CHT-09.2 | A private conversation with the agent, read only by its person | gap #760 |
| CHT-09.3 | The agent reads only through commands, with the asking person's rights | gap #760 |
| CHT-09.4 | A writing command is a proposal card; runs once, only after a confirmation by a person who may run it | gap #760 |
| CHT-09.5 | The admin configures name, provider, model, instructions and tool allow-list; switched off it does not answer | gap #760 |
| CHT-09.6 | Other bundles hand the agent a request in an artifact's thread | gap #760 |
| CHT-09.7 | Turns, tool calls, proposals and decisions in the event log; tokens per person and day limited | gap #760 |
| CHT-11.1 | Installable PWA with manifest, icons and own start address, own window | gap #762 |
| CHT-11.2 | The app shows only spaces, chat, threads and the agent conversation | gap #762 |
| CHT-11.3 | The app signs in like the platform and has exactly the person's rights | gap #762 |
| CHT-11.4 | Live messages; desktop notification for mentions and proposals if allowed | gap #762 |
| CHT-11.5 | Design, keyboard and accessibility checks and an own size budget | gap #762 |
| CHT-10 | Open chat API for native clients (whole requirement, kept open by the owner, not built) | later #761 |
