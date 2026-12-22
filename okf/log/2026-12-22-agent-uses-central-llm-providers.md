---
type: log-entry
date: 2026-12-22T08:00
kind: Decision and code
issues: [854, 760]
---

The agent asks the BI platform's central OpenAI-compatible providers (slice
4b, PR 978) instead of a client of its own: key file, zone refusal, budgets
and the clearance of the connection stay in one place
([page](/architecture/ai-agent-answering.md)). Tool outputs are paired with
their calls by order. Decided without the owner [V].
