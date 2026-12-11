---
type: log-entry
date: 2026-12-11T18:00
kind: Feature
issues: [336]
---

First slice of the software catalog: Backstage's `catalog-info.yaml` read
with limits, validated per kind, written back canonically; entities stored
per source, list and entity pages, REST and MCP, demo set
([software-catalog](/architecture/software-catalog.md)). Two findings made
generic checks: UI keys from data go through `uiKey`, and Tailwind reads
classes only from the web client.
