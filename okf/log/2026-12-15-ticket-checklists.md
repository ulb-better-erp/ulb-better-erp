---
type: log-entry
date: 2026-12-15T16:30
kind: Feature
---

Tickets register as a checklist host (#391, WI-07.2): the service team
keeps a checklist on a ticket through `work_items.checklists.*`, the
requester gets `404` and the ticket page leaves it out. The criterion
WI-07.2 moves from gap to test (`tests/ticket_checklists.rs`), which
also unblocks the board bundle in `cargo xtask queue`
([work items](/architecture/work-items.md)).
