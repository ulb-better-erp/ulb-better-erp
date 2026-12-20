---
type: log-entry
date: 2026-12-19T21:00
kind: Feature
issues: [421]
---

Pipeline versions get a diff and a restore on REST and MCP, the console
gets import and export as an account, and Python nodes their own key
(#421 rest, PIPE-03.2, PIPE-10.1). An Opus reviewer wrote the tests red
first; its final check found that the console accepted disabled
accounts, now refused with a test.
