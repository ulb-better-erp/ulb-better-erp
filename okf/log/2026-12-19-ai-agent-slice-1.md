---
type: log-entry
date: 2026-12-19T01:30
kind: Decision and code
issues: [760]
---

CHT-09 starts with slice 1 (pure logic). **[D]** The tool loop of the BI
chat (#416) did not exist yet, so the shared loop is built first as
`ulb_core::agent` and the BI chat takes it from there; no second loop. The
loop is a state machine without transport, so each caller keeps its own
provider call, tool execution and audit. The bundle page
`okf/architecture/ai-agent.md` comes in its own pull request before the
code, because the abuse check wants a page for every non-stub bundle crate;
its tests are named in a later documentation pull request once they exist.
