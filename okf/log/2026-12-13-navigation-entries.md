---
type: log-entry
date: 2026-12-13T14:30
kind: Fix
issues: [364]
---

Recording the preview showed that the ticket portal, the software
catalog, the workflows and the work item cards of a space were only
reachable by typing their address. Bundles now register navigation
entries (`NavEntry`) and the space page gets the slots "Arbeitselemente"
and "Anfragen"; `tests/navigation.rs` fails for any page nobody can click
to ([shell](/architecture/shell.md), DS-NAV-04 in
[layout](/design/layout.md)).
