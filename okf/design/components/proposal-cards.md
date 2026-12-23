---
type: Design
title: ProposalCards
description: The agent's proposals as cards in the chat, with Bestätigen and Ablehnen for a person who may decide (CHT-09.4).
tags: [ui, components, chat, ai]
status: draft
generated: { by: claude-code/sonnet-5.5, at: 2026-12-23T09:00:00Z }
---

# `ProposalCards` (`resources/js/shell/ProposalCards.tsx`)

The list "Vorschläge des Agenten" of the chat column and the chat app
([slice 5](/architecture/ai-agent-proposals.md)): one card per writing tool
call of the agent, in the space chat of a space and in the private
conversation ([`AgentConversation`](/design/components/agent-conversation.md)).
The list is not there while no card exists.

| State | Text | Buttons | Check |
|---|---|---|---|
| waiting | "Wartet auf Bestätigung" | "Bestätigen" and "Ablehnen", only for a person who may decide | `proposalApi.test.ts` |
| confirmed | "Bestätigt und ausgeführt" | none | `proposalApi.test.ts` |
| failed | "Fehlgeschlagen (Status 422)" | none | `proposalApi.test.ts` |
| rejected | "Abgelehnt" | none | `proposalApi.test.ts` |
| expired | "Abgelaufen" | none | `proposalApi.test.ts` |

A card shows the command, its description and the values as the model sent
them (text as it is, anything else as JSON, never as markup). A press that the
server refuses shows the server's text once above the list; the card itself
shows only the status number. It reuses the colours and sizes the chat column
already ships, so the CSS budget holds.
