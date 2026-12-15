---
type: log-entry
date: 2026-12-15T02:30
kind: Fix
---

The release pull request 26.12.1 failed the mutation floor (80 %) in eight
files of the bundles approvals, software-catalog, wiki and work-items:
28 surviving mutants. Tests now catch each of them: wrong writer sources
registered in a test binary of their own (`tests/writer_sources.rs`), the
switch check of a rule's space, files of another space never listed with
a work item, the docs' first page, the one-minute freshness and the
two-mebibyte picture limit, the attach flag with files off, and a demo
promise for the catalog source (`tests/fixtures/demo-promises/`). Demo
existence checks chain `.filter()` instead of `&` (same query, no
operator to flip).
