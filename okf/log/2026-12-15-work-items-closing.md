---
type: log-entry
date: 2026-12-15T19:20
kind: Docs
issues: [21]
---

Closing package of bundle `work-items` (#21): slices #22, #23 and #24
merged. The page maps each shared acceptance criterion to the tests that
already hold it; WI-09.1 gets its `req:` marker and flips to `test`. The
abuse table had the ID WI9 twice; `cargo xtask abuse-tests` now refuses a
row ID used twice on a page. Unblocks the bundles that wait on
`work-items` in the queue (board, strategy-okr). See
[work-items](/architecture/work-items.md).
