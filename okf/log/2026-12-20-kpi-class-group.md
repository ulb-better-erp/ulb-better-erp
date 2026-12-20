---
type: log-entry
date: 2026-12-20T09:20
kind: Decision
issues: [706, 711]
---

The service lifecycle requirements are built in the order of the umbrella
#711, classes first ([service lifecycle](/architecture/service-lifecycle.md)).
CLS-01 (#706) is split into eight criteria, one per aspect: a fourth class
group for KPIs that governs metrics and BI aggregates, with a group minimum
for aggregates below the data class and four eyes from V3 on; the class
report and the repository mirror stay with DOC-05 and DOC-04.
