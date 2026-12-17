---
type: log-entry
date: 2026-12-17T06:30
kind: Feature
issues: [421]
---

Pipelines are stored with append-only versions (#421, PIPE-03, PIPE-09,
PIPE-10): import of a file on REST and MCP (canonical form, problems with
their lines), export of any version, history, index and show. Saving needs
`bi_platform.pipelines.author` and the clearance for every source; seeing
needs `.view` and the clearance for every source of every version, and a
hidden pipeline answers like a missing one, also to a save over it. The
demo set stores the demo pipeline in two versions.
