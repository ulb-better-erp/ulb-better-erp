---
type: log-entry
date: 2026-12-15T17:00
kind: Feature
---

Bundle `board`, first slice (#26): one Kanban board per space with
columns, the sub-columns "in Arbeit" and "fertig", WIP limits in the
header and drag and drop (or a keyboard path) to move cards; a done
column closes the GitLab issue through the outbox. The test fixture
`demo-board` of `tests/spaces.rs` gives way to the real bundle. BRD-03,
BRD-04.1/.2 and BRD-05.3/.4 move to test, the density switch stays a gap
(#284) ([board](/architecture/board.md)).
