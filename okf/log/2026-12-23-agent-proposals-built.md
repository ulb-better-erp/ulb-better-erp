---
type: log-entry
date: 2026-12-23T09:10
kind: Decision
issues: [826, 760]
---

Slice 5 of the agent is built as the design page says
([page](/architecture/ai-agent-proposals.md)), with three differences found
while building: the card list has no event of its own (it reloads on a press,
every 10 seconds and with a new answer), it sits above the timeline, and a
confirmation that the command refuses with `403`, `404` or `429` gives the
card back instead of ending it. The component has its own page
([page](/design/components/proposal-cards.md)). Decided without the owner [V].
