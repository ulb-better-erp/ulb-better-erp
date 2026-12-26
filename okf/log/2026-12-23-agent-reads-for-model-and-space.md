---
type: log-entry
date: 2026-12-23T15:20
kind: Decision and code
issues: [1073, 994]
---

What the chat agent may read for a language model and for the readers of
a space (PR 1088, [page](/architecture/ai-agent-answering.md), A21).
Nothing flagged as possibly V4 reaches a model, also not for a reviewer:
tool calls run as for a model, the agent answers in no flagged space or
thread, and the chat's reads keep a flagged thread from a model. In a
space a call runs without person sight and behind the V2 door, and only
reads declared `SameForReaders` are offered. Decided without the owner
[V]: allow by declaration (so far `chat.timeline` and `chat.members`;
other reads of a space stay in the private conversation until someone
reads what they answer and declares them), and a follow-up in a space
does not see the agent's previous answer while tools are on. Reviewed
three times by Fable; each round found a further door (the turn's own
context, the chat's thread blocks, mentions), which is why the rule now
sits in the declaration and in two scopes instead of in single commands.
Left open: AI clients over MCP for a reviewer (#1000).
