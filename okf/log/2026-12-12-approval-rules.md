---
type: log-entry
date: 2026-12-12T23:30
kind: Feature
issues: [44]
---

New bundle `approvals` (ANF-04, ANF-05): rules bind a run-time role to an
artifact type and/or a space; whoever wrote a document never approves it,
and an approval stops counting once its approver writes the document; a
transition can need the approvals through the new generic workflow
condition `hook` (`approvals.approved`). Page:
[approvals](/architecture/approvals.md).
