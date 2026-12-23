---
type: log-entry
date: 2026-12-23T07:10
kind: Decision
issues: [826, 760]
---

Design of slice 5, the proposal cards of the agent: a stored proposal per
writing tool call, a list of cards at the end of the chat, confirming runs
the command as the confirming person once, 24 hours, a log entry for each
step ([page](/architecture/ai-agent-proposals.md)). Cards sit in a list, not
inside a message, so no message has to be linked to a proposal. Decided
without the owner [V].
