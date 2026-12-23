---
type: log-entry
date: 2026-12-23T06:10
kind: Decision and code
issues: [994, 1073]
---

In a space the agent's answer is read by everyone there, so the audience
now decides what a turn gets (PR 1072,
[page](/architecture/ai-agent-answering.md), A20): tools only while the
context holds no entry of anyone else, only commands of that space, one
round of results, and the asker's entries framed apart from the chat.
The private conversation keeps every tool. Decided without the owner [V]:
the strict variant; follow-up questions that need data go to the private
conversation. Found in the review and left open as #1073: reads that show
a reader of the space what they could not fetch, flagged objects in the
class gate, answers given after a tool result. Reviewed twice by Fable.
