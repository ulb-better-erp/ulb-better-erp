---
type: log-entry
date: 2026-12-15T16:30
kind: Fix
issues: [285]
---

The release pull request's mutation run found five surviving mutants in
the search sources of the command palette (catalog, wiki, work items).
The generic search test now also requires every hit to match the term in
its title or link (a source returning everything of a space fails), and
two tests pin what the generic one cannot: the catalog finds an entity by
name when its title differs, and the work-item source reads enough
candidates that a title starting with the term ranks first and names the
item's own space.
