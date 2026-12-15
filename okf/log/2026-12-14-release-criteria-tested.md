---
type: log-entry
date: 2026-12-14T23:30
kind: Decision and code
issues: [389, 390, 391]
---

Every requirement is split into criteria with a scope for release 1
([acceptance](/requirements/acceptance.md)): 93 criteria name a test with
`// req: ID.n`, 131 rows are gaps with their issues.
`cargo xtask requirement-tests` fails on a release criterion without a test
and on a gap that has one. Scope [E], owner 2026-12-14: release 1 is the whole requirements file.
Found on the way: the tickets bundle never registered for incoming mail, so
requests by mail never became tickets (#389). `cargo xtask extension-points`
now fails on any extension point that nothing outside the tests registers,
unless `extension-points.txt` names why it waits. Also new: the approval
panel is checked to stand right of the document (ANF-08), the BI stack of
the repository is checked for Superset, pg_ducklake and Airflow.
