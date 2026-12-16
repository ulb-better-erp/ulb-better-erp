---
type: log-entry
date: 2026-12-15T19:30
kind: Feature
---

Second slice of bundle service-catalog (#91): every phase has the
sub-columns "in Arbeit" and "bereit", the register page is the board of the
phases, and a ready draft passes its decision point by the approvals of
type `SV` **[V]** ([Service catalog](/architecture/service-catalog.md)).
The approvals bundle gained the hook `OnApproved` (a type's bundle acts on
the last approval, whichever door it came through), `withdraw`, and counts
roles of a document without a space at the unit that owns it
(`OwnedType`).
