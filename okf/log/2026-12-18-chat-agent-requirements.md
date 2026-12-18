---
type: log-entry
date: 2026-12-18T09:50
kind: Docs
issues: [760, 761, 762]
---

Requirements from a conversation with the owner: CHT-09 "KI-Agent im
Chat" (#760, `system: ai-agent`), CHT-10 "Offene Chat-API für native
Clients" (#761, kept open, not built, no `ready`) and CHT-11 "Chat als
installierbare Desktop-App (PWA)" (#762), with criteria and the design
decisions for the build (one tool loop shared with the BI chat, tools are
registry commands with the person's rights, writes only as confirmed
proposal cards, PWA under `/chat-app/` on the same origin, no content in
the service worker cache). The owner put the chat into release 1 with
focus: rows on `okf/requirements/acceptance-chat-agent.md`, #760 and
#762 carry `prio:hoch` and no `gespräch`.
