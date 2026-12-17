---
type: log-entry
date: 2026-12-17T09:45
kind: Docs
issues: [667]
---

Requirement PIP-01 "Pipeline-Gesundheit wöchentlich messen" from a
conversation with the owner: file `okf/requirements/pip/PIP-01.md`,
issue #667 (`anforderung`, `system: ci`, `gespräch`), criteria
PIP-01.1 to .6 and the design decisions for the build (reuse of
`cargo xtask shared-files`, threshold file `pipeline-health.json`,
weekly workflow). The way of working gains the section "Pipeline
health": checks as local scripts before model judgement, and the
coordinator decides measures against run times and records each.
