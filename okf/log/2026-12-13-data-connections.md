---
type: log-entry
date: 2026-12-13T19:10
kind: Feature
issues: [369]
---

Every outbox handler now declares its connection and the class of the
data it sends; a delivery above the connection's clearance is held.
Clearances are raised by two persons, lowered by one; GitLab and mail
start at V2, every new connection kind at V1
([data access](/architecture/data-access.md)).
