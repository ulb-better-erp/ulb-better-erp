---
type: Design
title: AgentConversation
description: The private conversation with the AI agent in the chat column and the chat app (CHT-09.2).
tags: [ui, components, chat, ai]
status: draft
generated: { by: claude-code/sonnet-5.5, at: 2026-12-23T04:00:00Z }
---

# `AgentConversation` (`resources/js/shell/AgentConversation.tsx`)

The panel of the chat column (and so of the chat app) for the private
conversation with the agent ([slice 4c](/architecture/ai-agent-answering.md)).
A switch at the top of the column, "Raum-Chat" or "Agent", shows either the
space chat or this panel; the conversation belongs to the person, not to a
space, so it is the same in every space.

| State | Shows | Check |
|---|---|---|
| loading | "Lädt …" | `agentApi.test.ts` |
| no message yet | "Noch keine Nachrichten. Fragen Sie den Agenten etwas." | `agentApi.test.ts` |
| messages | the newest 50, oldest first, "Sie" and "Agent" as author, older ones on a button | `agentApi.test.ts` |
| last message is the person's | "Der Agent antwortet …" (reload every 4 s) | `agentApi.test.ts` |
| agent off (404) | "Der Agent ist nicht eingeschaltet." | `agentApi.test.ts` |

New messages arrive over `users.{id}.agent` (event `agent.message`); without
live delivery, or as a fallback, the panel reloads on a timer. Clearing asks
once ("Gespräch löschen", then "Gespräch endgültig löschen"). It reuses the
colours and sizes the chat column already ships, so the CSS budget holds.
