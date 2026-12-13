---
type: log-entry
date: 2026-12-13T20:20
kind: Feature
issues: [369]
---

Incoming data follows the clearance too: every queued job declares its
flow and an external one asks before it reads; webhooks declare their
connection and are not taken while held. A source scan finds every job
([data access](/architecture/data-access.md)).
