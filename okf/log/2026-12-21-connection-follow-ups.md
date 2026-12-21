---
type: log-entry
date: 2026-12-21T02:30
kind: Decision and code
---

The follow-ups of #369 are built: over MCP no list, search or page names
a catalog service above the door's clearance (#835, PR 858); the catalog
merge request waits for its service's `gitlab` link, which the catalog
read makes once for a new GitLab entity (#834, PR 909); suspending or
resuming a link appends an event to the history of the catalog entry,
now the artifact type `CE` (#833, PR 910).

Decisions by the thread [V], as the owner asked threads to decide
(2026-12-16): catalog metadata counts as the service's data class; the
read links only while the class may move over gitlab; `CE` cannot be
flagged V4 until the catalog's doors check flags (#860). BI and metrics
answers over MCP only hold V3 in zone V3 and follow in #848.
