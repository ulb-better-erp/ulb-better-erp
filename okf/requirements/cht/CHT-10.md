---
type: Requirement
title: "CHT-10 Offene Chat-API für native Clients"
description: "Requirement CHT-10 (chat) from a conversation of 2026-12-18: a documented chat API a native chat-only client connects to; kept open, not built now."
tags: [requirements, cht, chat, api, client]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T09:45:00Z }
x-ulb-issue: 761
x-ulb-origin: conversation
x-ulb-system: chat
x-ulb-aspects: open
sources:
  - id: owner
    resource: project thread "Add chat agent and desktop chat client", 2026-12-18 09:34 UTC
    title: "ach und der chat muss als native desktop app installierbar sein, also da muss eine api verfügbar für sein, dass man sich dann connecten kann mit einem client. der muss auch nur chat machen, nicht unbedingt das gesamte ERP system."
  - id: owner-later
    resource: project chat, 2026-12-18 09:35 UTC
    title: "ja API offen halten als anforderungen, aber muss nicht implementiert werden."
  - id: zones
    resource: /architecture/zones.md
    title: "Bearer tokens of technical accounts (zone reader), general API tokens #89"
---

# CHT-10 Offene Chat-API für native Clients

The owner's text, word for word ([owner]):

> ach und der chat muss als native desktop app installierbar sein, also
> da muss eine api verfügbar für sein, dass man sich dann connecten kann
> mit einem client. der muss auch nur chat machen, nicht unbedingt das
> gesamte ERP system.

Later the same morning ([owner-later]): „ja API offen halten als
anforderungen, aber muss nicht implementiert werden.“ So this file keeps
the requirement; the issue has no `ready` and the queue does not start
it. The installable app comes first as a PWA (CHT-11), which needs no new
API because it runs on the platform's own origin.

## Criteria

- **CHT-10.1** A native client signs in for one person without a
  password in the client (device flow: the client shows a code, the
  person confirms it in the browser) and gets a token limited to chat
- **CHT-10.2** With that token the client reaches only the chat and the
  agent commands (spaces with a chat, timeline, threads, write, agent
  conversation, confirm or reject a proposal), with the person's rights
- **CHT-10.3** The client receives messages live over the same Pusher
  protocol as the browser; the channel check accepts the token
- **CHT-10.4** The API is described in a machine-readable document
  (OpenAPI) that the platform serves and a test keeps equal to the
  commands
- **CHT-10.5** Each person sees and revokes their connected devices; a
  revoked token stops at once, live channel included

## Decisions

* **[D]** No second API: the chat API is the registry's REST door of the
  existing chat commands ([zones] bearer pattern), narrowed by the
  token's scope; it builds on the personal tokens of #89.
* **[D]** Tokens are stored only as hashes and shown once, as the zone
  reader token.
* **[U]** Who builds a native client (own code, or a generic client) is
  open; not part of release 1 unless the owner says so.
